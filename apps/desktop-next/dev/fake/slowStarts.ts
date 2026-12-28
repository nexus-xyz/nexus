import type { Listed, Pushed } from './pushed'

// A new cloud session as Gateway has it: made at once, and then its machine comes up. Until the agent runs, the session
// is `starting`: its log is empty, nothing tells its first message, and what is sent waits in its queue. A start that
// fails ends the session: it takes nothing more, and the queue it tells is empty. The engine's fake starts at once, so
// what it says of such a session is held back here until then.
//
// The first message picks how it goes: "no room", "setup breaks", "too slow", "old machine" and "machine breaks" fail in
// a step, and "sticks" stays in its third one. Any other comes up. The machine of one with "won't go" is never said to be gone.
//
// A session that runs loses its machine a moment after a message with "the machine dies". As in Gateway, it is `failed`
// then, takes nothing more, and tells nothing of the messages that waited: only `getTurn` still knows that they never ran.

interface Frame {
  id?: number
  ok?: unknown
  event?: string
  payload?: Record<string, unknown>
}
type Row = Record<string, unknown> & { id: string; state: string }
interface Failure {
  message: string
  code?: string
  retry?: boolean
}

const FAILS: [RegExp, number, Failure][] = [
  [/no room/i, 0, { message: 'No machine is free.', code: 'out_of_capacity', retry: true }],
  [/old machine/i, 1, { message: 'The machine runs Nexus 0.14.0, which cannot start this session.', code: 'runner_out_of_date', retry: false }],
  [/too slow/i, 2, { message: 'The session did not start within 30 minutes: the machine was still cloning the repository.', code: 'start_timed_out', retry: true }],
  [/setup breaks/i, 3, { message: 'Setting up acme/docs failed: npm ERR! code E404 at https://registry.npmjs.org/@acme%2ftokens' }],
  [/machine breaks/i, 1, { message: "The session's cloud machine failed or was deleted." }],
]

interface Start {
  state: 'starting' | 'failed'
  text: string
  machine: string
  held: string[]
}

export class SlowStarts {
  readonly #all = new Map<string, Start>()
  /** The engine's fake calls each new session one of this computer. */
  readonly #cloud = new Map<string, string>()

  /** The messages that wait, by session. */
  readonly #waits = new Map<string, { turn: string }[]>()
  /** The last event of each session. */
  readonly #heads = new Map<string, number>()
  /** Sessions that ran and then lost their machine: nothing is logged after that. */
  readonly #dead = new Set<string>()
  /** Messages that waited when their session ended. */
  readonly #never = new Set<string>()

  constructor(
    private readonly step: number,
    private readonly pushed: Pushed,
    /** Gives a frame that was held back to the app, as if it came now. */
    private readonly release: (frame: string) => void,
    /** What waited in a session that failed is still told, and held. */
    private readonly keeps = false,
  ) {}

  /** The answer to `createSession`, before the app has it. */
  made(frame: Frame, text: string) {
    const row = (frame.ok as { row?: Row } | undefined)?.row
    if (!row) return
    const machine: Listed = { id: `cm_${row.id}`, name: 'Cloud', sessionId: row.id, state: 'queued' }
    this.#cloud.set(row.id, machine.id)
    this.#all.set(row.id, { state: 'starting', text, machine: machine.id, held: [] })
    Object.assign(row, this.#row(row))
    const [, at, failure] = FAILS.find(([says]) => says.test(text)) ?? []
    void this.pushed.begin(machine, this.step, /sticks/i.test(text) ? 2 : at, failure).then((up) => this.#ends(row.id, up))
  }

  #ends(session: string, up: boolean) {
    const one = this.#all.get(session)
    if (!one) return
    if (up) this.#all.delete(session)
    else {
      one.state = 'failed'
      this.#neverRan(session)
    }
    // Its row is told again, and what was held back when it is up.
    if (up) for (const frame of one.held) this.release(frame)
    else {
      this.release(JSON.stringify({ event: 'sessionQueue', payload: { session, queue: this.#held(session) }, all: session }))
      this.release(JSON.stringify({ event: 'row', payload: { session } }))
    }
    if (up) this.release(JSON.stringify({ event: 'row', payload: { session } }))
  }

  /** The field `heldBy` is newer than the protocol's types here. */
  #held = (session: string) => (this.keeps ? (this.#waits.get(session) ?? []).map((one) => ({ ...one, held: true, heldBy: 'engine' })) : [])
  #neverRan(session: string) {
    for (const { turn } of this.#waits.get(session) ?? []) this.#never.add(turn)
  }
  #dies(session: string) {
    this.#neverRan(session)
    this.#dead.add(session)
    this.release(JSON.stringify({ event: 'sessionQueue', payload: { session, queue: this.#held(session) }, all: session }))
    this.release(JSON.stringify({ event: 'row', payload: { session } }))
  }

  /** What a call to a session that did not start gets, or undefined for one that the fake answers. */
  refuses(call: string | undefined, session: string): object | undefined {
    if ((this.#all.get(session)?.state !== 'failed' && !this.#dead.has(session)) || !/^(sendSessionMessage|changeQueuedMessage|interruptSession|configureSession)$/.test(call ?? '')) return undefined
    return { type: 'invalid_request_error', code: 'session_ended', message: 'This session ended. Start a new one.', param: 'session' }
  }

  /** Its agent has nothing yet: it starts, or it failed before that. */
  going = (session: string) => this.#all.has(session)

  /** How long its machine takes to go, before the server says anything. Forever for "won't go". */
  leaves(session: string): number | undefined {
    const one = this.#all.get(session)
    return one && (/won't go/i.test(one.text) ? Infinity : this.step)
  }

  /** The machine of a session that is deleted. Gone before the session is. */
  gone(session: string) {
    const one = this.#all.get(session)
    this.#all.delete(session)
    this.pushed.remove(one?.machine ?? `cm_${session}`)
  }

  #row(row: Row): Partial<Row> {
    const one = this.#all.get(row.id)
    const machine = this.#cloud.get(row.id)
    return { ...(machine && { where: { kind: 'cloud', machine } }), ...(one && { state: one.state, busy: false, ...(one.state === 'failed' && { queued: 0 }) }), ...(this.#dead.has(row.id) && { state: 'failed', busy: false, openPrompts: 0, queued: 0 }) }
  }

  /** A frame of the fake as Gateway would say it. Undefined: not yet. `call`: what it answers. */
  onto(text: string, call?: string, args: Record<string, unknown> = {}): string | undefined {
    if (this.#cloud.size === 0) return text
    const frame = JSON.parse(text) as Frame
    const about = String(frame.payload?.session ?? args.session)
    const one = this.#all.get(about)
    const dead = this.#dead.has(about)
    const head = this.#heads.get(about) ?? 0
    if (dead && frame.event === 'sessionQueue') return undefined
    if (dead && frame.event === 'sessionLive') Object.assign(frame.payload!, { head, turn: null, partials: [], prompts: [], queue: this.#held(about) })
    if (frame.event === 'sessionEvents') {
      const events = frame.payload!.events as { seq: number }[]
      if (dead) frame.payload!.events = events.filter(({ seq }) => seq <= head)
      else this.#heads.set(about, Math.max(head, ...events.map(({ seq }) => seq)))
    }
    const queue = frame.payload?.queue as { turn: string }[] | undefined
    if (queue && one?.state !== 'failed' && !dead) this.#waits.set(about, queue)
    if (call === 'sendSessionMessage' && frame.ok && /the machine dies/i.test(String(args.text))) setTimeout(() => this.#dies(about), 1_000)
    if (call === 'getTurn' && this.#never.has(String(args.turn))) return JSON.stringify({ id: frame.id, ok: { id: args.turn, state: 'interrupted', endedAt: new Date().toISOString() } })
    if (frame.event === 'sessionEvents' && one) return void one.held.push(text)
    if (frame.event === 'sessionQueue' && one?.state === 'failed') return undefined
    if (frame.event === 'sessionLive' && one) Object.assign(frame.payload!, { head: 0, turn: null, partials: [], ...(one.state === 'failed' && { queue: this.#held(about) }) })
    if (call === 'listSessionEvents' && one && frame.ok) frame.ok = { ...(frame.ok as object), events: [], head: 0 }
    const rows = (list: unknown) => Array.isArray(list) && (list as Row[]).forEach((row) => Object.assign(row, this.#row(row)))
    rows(frame.payload?.rows)
    const ok = frame.ok as { rows?: Row[]; row?: Row } | undefined
    rows(ok?.rows)
    if (ok?.row) Object.assign(ok.row, this.#row(ok.row))
    return JSON.stringify(frame)
  }
}
