import { replaceEqualDeep } from '@tanstack/react-query'
import { useEffect } from 'react'
import { createStore, useStore, type StoreApi } from 'zustand'
import type { SessionPush, Watch, WatchItem } from '@shared/nexus-kit/protocol/client'
import { type Phase, SessionStore } from '@shared/nexus-kit/protocol/session-store'
import type { OpenPrompt, PromptOption, QueuedMessage, SessionAction, SessionRequest, StoredEvent } from '@shared/nexus-kit/protocol/types'
import { sessionStatus, SessionView } from '@shared/view-models'
import { core, type CoreServerName } from '@/services/core'
import { useCloudOff } from '../connection'
import { onScopeReset, samePerson, scopedStore } from '../scope'
import { useSettings } from '../settings'
import { type CloudStart, dropStart, useCloudStarts, waits } from './cloudStarts'
import { knownSession, takeRow, useLists, useServerOf } from './lists'
import { beginsInTurn, changes, fills, FIRST, HURRY, IDLE, longEnough, readPart, startIn, STEP } from './older'
import { arrived, discardMessage, seesStopped, type Unsent, unsentOf, useGoing, useOutbox, withoutGoing } from './outbox'
import { hasEnded, overRows } from './over'
import { OpenQuestions } from './questions'
import { rowSaying } from './saying'
import { type Begun, isFresh, isStart, useStarts } from './starts'
import { dropWaited, seesQueue } from './waited'
import { type Ask, type Lost, type Row, Timeline, wordsOf } from './timeline'

// The sessions on screen, live. Each has the shared SessionStore, fed by one watch. What arrives between two frames
// becomes one snapshot, so a fast stream costs one draw a frame. A closed session stays warm for a while: it takes what
// arrives, and works out what to show only when somebody looks.
//
// A session opens with its last events (./older.ts), whatever its length. The rest is read while the person looks at
// them, and for whoever needs it: `readBack`. Until then `from` says that there is more, and a view that counts or
// searches the whole session waits for it (`useWhole`) or says nothing.

/** A prompt that waits on the person, with the tool call it is about. */
export type Prompt = OpenPrompt & { ask?: Ask }
/** Its question is in a part of the log that is not here. One for a sign-in has none. */
const lacks = ({ ask, kind }: Prompt) => !ask && kind !== 'signIn'

/** What a view reads. Each field keeps its identity while it does not change. */
export interface LiveSession {
  rows: readonly Row[]
  /** The rows without the ends that stream or wait to be sent: the first of `rows`. The same array from one token to the next. */
  settled: readonly Row[]
  prompts: readonly Prompt[]
  queue: readonly QueuedMessage[]
  /** What the agent asks of the app beside its prompts, the oldest first. Undefined: the server does not list them. */
  requests?: readonly SessionRequest[]
  /** What the agent changed in the app that can still be undone. */
  actions: readonly SessionAction[]
  /** What waited when the engine or the agent went (./lost.ts). */
  lost: readonly Lost[]
  /** The agent's slash commands. */
  commands: readonly string[]
  phase: Phase
  /** The turn that runs now. */
  turn?: { id: string; startedAt?: string | null }
  /** The last turn that ended. A turn can begin and end between two draws: `turn` alone does not tell that it was. */
  ended?: string
  status?: { label: string; detail?: string }
  /** It has not begun: what shows is the first message, as this device has it. */
  starts?: boolean
  /** It shows the part kept from before, and the server has not answered yet. Nothing that may be over by now is in it:
   *  no turn, no prompt, nothing that waits, and nothing to press on a row. */
  kept?: boolean
  /** Whether the session showed at least once. */
  loaded: boolean
  /** How many events before `rows` are not in them. 0: this is the whole session. */
  from: number
  /** The older events did not come. Nobody asks again before the person does. */
  stuck?: boolean
}

const sameRows = (a: readonly Row[], b: readonly Row[]) => a.length === b.length && a.every((row, at) => row === b[at])
const EMPTY: LiveSession = { rows: [], settled: [], prompts: [], queue: [], actions: [], lost: [], commands: [], phase: { kind: 'catchingUp' }, loaded: false, from: 0 }

/** The key of a start's first message. */
const FIRST_ONE = 'first'

/** Who waits for older events, until `enough`. */
interface Goal {
  enough(live: LiveSession): boolean
  step: number
  /** Nobody waits for it: it reads on while there is nothing else to do. */
  idle?: boolean
  done(got: boolean): void
}
/** The last event of the sessions that were open, so that one opens again without asking for it. */
const heads = new Map<string, number>()

/** The last part of a session, as it was on screen: it shows at once the next time, and only what came since is asked
 *  for. In memory only, never on the disk. */
interface Tail {
  server: CoreServerName
  events: readonly StoredEvent[]
}
/** The most sessions whose last part is kept, the oldest first in the map. */
const TAILS = 30
const tails = new Map<string, Tail>()
/** Deleted sessions, or otherwise gone from the lists: nothing of them is kept, also by a view that closes later. */
const gone = new Set<string>()
let watching = false
/** From the first session that is read, so that one that is deleted here or elsewhere loses what was kept. */
function watchGone() {
  if (watching) return
  watching = true
  useLists.subscribe(({ sessions, beside }, was) => {
    for (const [now, before] of [[sessions, was?.sessions], [beside, was?.beside]] as const) {
      if (now === before || !(before instanceof Map)) continue
      for (const id of before.keys()) {
        if (sessions.has(id) || beside?.has(id)) continue
        gone.add(id)
        tails.delete(id)
      }
    }
    for (const id of gone) if (sessions?.has?.(id) || beside?.has(id)) gone.delete(id)
  })
}
function keepTail(session: string, server: CoreServerName, events: readonly StoredEvent[]) {
  if (gone.has(session)) return
  let part = events.slice(-FIRST * 2)
  // A part that is not the whole session begins where it tells no half of a story.
  if (part.length && part[0]!.seq > 1) {
    let at = startIn(part)
    if (at < 0) at = startIn(part, true)
    part = at < 0 ? [] : part.slice(at)
  }
  // Nexus's service takes a conversation that is watched as read, and it numbers its events its own way.
  if (server === 'nexus' || part.length === 0) return
  tails.delete(session)
  tails.set(session, { server, events: part })
  if (tails.size > TAILS) tails.delete(tails.keys().next().value!)
}

/** A message of a start, as this device has it. */
const said = (key: string, text: string, files = 0): Row => ({ kind: 'user', key: `sent:${key}`, ...wordsOf(text), images: Array.from({ length: files }, () => ({ type: '' })), sending: 'sending' })

/** What the agent does. */
const AT_WORK = new Set(['text', 'thinking', 'tool', 'turnEnd'])
/** Its log has the first message, or went past it. A turn that only began has the message a moment later. */
const HAS_IT = new Set(['user', ...AT_WORK])

/** So long after its queue is empty a start says that it failed, at most, in ms. */
const FAILS_SOON = 1_000

class Live {
  readonly snapshot: StoreApi<LiveSession> = createStore(() => EMPTY)
  #store: SessionStore
  readonly #view = new SessionView()
  #timeline = new Timeline()
  #watch: Watch | undefined
  #closed = false
  /** The events before the store's own. */
  #older: readonly StoredEvent[] = []
  /** The `seq` before the first event that is here, and before the first that shows. */
  #low = 0
  #from = 0
  /** Where it begins is settled. */
  #placed = false
  /** The rows are to be read again from the first event that shows. */
  #again = false
  readonly #goals = new Set<Goal>()
  #reading = false
  #stuck = false
  /** Older events came before the view was on the screen. They wait for `#bring`. */
  #late = false
  /** The view that looks has had its first picture. */
  #drawn = false
  /** The person's messages on their way (./outbox.ts). */
  #sending: [string, Unsent][]
  readonly #unsent: () => void
  readonly #going: () => void
  /** The person's words of a cloud start whose log does not have them yet (./cloudStarts.ts). */
  #start: CloudStart | undefined
  /** When the queue of a start got empty. */
  #emptied: number | undefined
  /** Nothing of the agent is there yet. */
  #begins: boolean
  readonly #starting: (() => void)[]
  #matched = 0
  #frame: (() => void) | undefined
  #timer: ReturnType<typeof setTimeout> | undefined
  #showing: ReturnType<typeof setTimeout> | undefined
  /** Nobody looks, and something came that `snapshot` does not show yet. */
  #behind = false
  #seen = false
  /** `#open` counts: a later one takes over from the one before it. */
  #opening = 0
  /** What shows came from `tails`, and the server has not answered yet. */
  #kept = false

  constructor(
    readonly session: string,
    readonly server: CoreServerName,
  ) {
    watchGone()
    this.#store = new SessionStore(session)
    this.#sending = unsentOf(session)
    this.#unsent = useOutbox.subscribe(() => {
      const next = unsentOf(session)
      if (next.length === this.#sending.length && next.every(([, one], at) => one === this.#sending[at]![1])) return
      this.#sending = next
      // The answer names the turn, and that turn's event may be here already.
      this.#matched = 0
      this.#schedule()
    })
    this.#going = useGoing.subscribe(this.#schedule)
    this.#start = useCloudStarts.getState()[session]
    this.#begins = !!this.#start
    // Its page is on the screen with these rows already.
    if (isFresh(session) && this.#start) this.snapshot.setState({ rows: this.#started(), starts: true, loaded: true })
    this.#starting = [
      useCloudStarts.subscribe((all) => {
        if (all[session] === this.#start) return
        this.#start = all[session]
        if (this.#start) this.#begins = true
        this.#schedule()
      }),
      // A start that fails says so on its row, and so does a session that ends or asks no more.
      useLists.subscribe(({ sessions }, was) => {
        const [now, before] = [sessions.get(session)?.row, was.sessions.get(session)?.row]
        // What waited for a start that fails leaves the queue at once, so it is among the rows in the same picture.
        if (this.#start && this.#seen && now?.state === 'failed' && before?.state !== 'failed') this.#draw()
        else if (now?.state !== before?.state || now?.openPrompts !== before?.openPrompts) this.#schedule()
      }),
    ]
    const tail = tails.get(session)
    if (tail?.server === server && !this.#start) this.#openFrom(tail)
    else void this.#open()
  }

  /** Shows the part that was kept, and asks only for what came after it. */
  #openFrom({ events }: Tail) {
    this.#opening++
    this.#kept = true
    this.#low = this.#from = events[0]!.seq - 1
    this.#store = new SessionStore(this.session, this.#low)
    this.#store.take({ kind: 'push', push: { event: 'sessionEvents', payload: { session: this.session, events: [...events] } } } as WatchItem<SessionPush>)
    this.#placed = this.#again = true
    this.#watchFrom(this.#store.after)
    this.#draw()
    // Too little to fill the window: what is before it comes in above.
    if (this.#low > 0 && !fills(rowsOf(events))) this.#want((live) => fills(live.rows))
  }

  async #open() {
    const opening = ++this.#opening
    let head = heads.get(this.session)
    try {
      head ??= (await core(this.server).call('listSessionEvents', { session: this.session, after: 0, limit: 1 })).head
    } catch {
      // A server that does not say how long the session is gives all of it.
    }
    if (this.#closed || opening !== this.#opening) return
    this.#low = this.#from = Math.max(0, (head ?? 0) - FIRST) || 0
    this.#store = new SessionStore(this.session, this.#low)
    this.#watchFrom(this.#low)
  }

  #watchFrom(after: number) {
    this.#watch = core(this.server).watchSession(this.session, after, (item: WatchItem<SessionPush>) => {
      // The server has less than what was kept, or will not go on from there: the session is read as a new one.
      if (this.#kept && (item.kind === 'restarted' || item.kind === 'ended')) return this.startOver()
      if (item.kind === 'push' && item.push.event === 'sessionLive') this.#kept = false
      if (item.kind === 'restarted' || item.kind === 'ended') {
        // From here on the store has the whole session, or nothing.
        this.#older = []
        this.#low = this.#from = 0
        this.#again = true
      }
      if (!this.#store.take(item)) return
      // Its first picture does not wait for the next frame.
      if (this.#seen && !this.snapshot.getState().loaded && this.#store.phase.kind !== 'catchingUp') this.#draw()
      else this.#schedule()
    })
  }

  /** Its events never came: they are asked for once more. */
  openAgain() {
    this.#watch?.end()
    this.#placed = this.#kept = false
    tails.delete(this.session)
    this.snapshot.setState({ phase: EMPTY.phase, loaded: false })
    void this.#open()
  }

  /** Another server has the session now, and it numbers the events its own way: nothing that is here counts. */
  startOver() {
    this.#older = []
    this.#late = this.#stuck = false
    this.#store = new SessionStore(this.session)
    this.#timeline = new Timeline()
    this.openAgain()
  }

  /** Every event that is here and shows. */
  #shown(): readonly StoredEvent[] {
    const all = this.#older.length ? [...this.#older, ...this.#store.events] : this.#store.events
    return this.#from > this.#low ? all.slice(this.#from - this.#low) : all
  }

  /** The person's view is not drawn before its beginning is a good one, and fills the window. */
  #place(): boolean {
    if (this.#placed) return true
    if (this.#low > 0) {
      if (this.#store.phase.kind === 'catchingUp') return false
      this.#from = this.#low
      const all = this.#shown()
      let at = startIn(all)
      const enough = () => at >= 0 && fills(rowsOf(all.slice(at)))
      let good = enough()
      // The last turn is longer than this part: its end is enough to look at, and the rest comes in above.
      if (!good) {
        const whole = at
        at = startIn(all, true)
        good = enough()
        if (!good) at = whole
      }
      if (!good && !longEnough(all) && !this.#stuck) return (void this.#read(all.length * 2), false)
      this.#from = this.#low + Math.max(at, 0)
    }
    this.#again = true
    return (this.#placed = true)
  }

  /** Reads the part before what is here. */
  async #read(size: number) {
    if (this.#reading || this.#low === 0) return
    this.#reading = true
    const [low, after] = [this.#low, Math.max(0, this.#low - size)]
    const opening = this.#opening
    const part = await readPart(this.server, this.session, after, low).catch(() => undefined)
    this.#reading = false
    if (this.#closed) return
    // Started over meanwhile: these events are another log's.
    if (this.#low !== low || opening !== this.#opening) return this.#serve()
    if (part) {
      this.#older = [...part, ...this.#older]
      this.#low = after
      this.#meet(part)
      // Working out thousands of rows would hold up the view that the person comes back to.
      const soon = this.#seen && !this.#drawn && [...this.#goals].every(({ idle }) => idle)
      if (this.#placed && (soon || (!this.#seen && this.#goals.size === 0))) return void (this.#late = true)
      if (this.#placed) this.#extend()
    } else this.#stuck = true
    this.#draw()
  }

  /** The older events that waited show now. */
  #bring() {
    if (!this.#late || this.#closed) return
    this.#extend()
    this.#draw()
  }

  /** Shows what is here of the older events, from a good beginning. */
  #extend() {
    this.#late = false
    const part = this.#older.slice(0, this.#from - this.#low)
    const at = this.#low === 0 ? 0 : startIn(part)
    if (at < 0 && !longEnough(part)) return
    this.#from = this.#low + Math.max(at, 0)
    this.#again = true
  }

  /** Reads on for whoever waits. */
  #serve() {
    const now = this.snapshot.getState()
    if (!now.loaded) return
    for (const goal of [...this.#goals]) {
      const got = now.from === 0 || goal.enough(now)
      if (!got && !this.#stuck) continue
      this.#goals.delete(goal)
      goal.done(got)
    }
    if (this.#goals.size) void this.#read(Math.max(...[...this.#goals].map(({ step }) => step)))
  }

  /** Reads older events until `enough`, or until all are here. Answers whether they are. */
  readBack(enough: Goal['enough'], step: number, signal?: AbortSignal): Promise<boolean> {
    return new Promise((done) => {
      const goal: Goal = {
        enough,
        step,
        idle: step <= STEP,
        done(got) {
          signal?.removeEventListener('abort', stop)
          done(got)
        },
      }
      const stop = () => this.#goals.delete(goal) && goal.done(false)
      this.#goals.add(goal)
      this.#stuck = false
      signal?.addEventListener('abort', stop)
      this.fresh()
      // Somebody waits for them. Who only reads on does not.
      if (!goal.idle) this.#bring()
      this.#serve()
      this.#schedule()
    })
  }

  /** The row that shows the event at `seq`. */
  rowAt(seq: number): string | undefined {
    return seq > this.#from ? this.#timeline.rowAt(seq) : undefined
  }

  /** How many events are here. */
  get held(): number {
    return this.#store.after - this.#low
  }

  /** Draws with the next frame. A hidden window has no frames. */
  #schedule = () => {
    if (this.#frame) return
    // A message on its way is looked for in any case: its arrival is not only for the eye.
    if (!this.#seen && this.#sending.length === 0 && this.#goals.size === 0) return void (this.#behind = true)
    if (document.hidden) {
      const timer = setTimeout(this.#draw, 250)
      this.#frame = () => clearTimeout(timer)
    } else {
      const frame = requestAnimationFrame(this.#draw)
      this.#frame = () => cancelAnimationFrame(frame)
    }
  }

  #draw = () => {
    this.#frame?.()
    this.#frame = undefined
    this.#behind = false
    if (this.#closed || !this.#place()) return
    const { events, partials, currentTurn, turns, queue, phase } = this.#store
    // The server has fewer events than before: the session starts over.
    const again = this.#again || this.#store.after < this.#timeline.seq
    // Only what came since the last draw: the reveal goes through what it is given on every token.
    const from = events.length < this.#matched ? 0 : Math.max(this.#matched - 1, 0)
    this.#match(events)
    if (again) {
      const [was, shown] = [this.#timeline, this.#shown()]
      this.#timeline = new Timeline(was, this.#from > 0 && beginsInTurn(shown))
      this.#timeline.read(shown)
      this.#timeline.keep(was)
      this.#again = false
    } else this.#timeline.read(events)
    if (this.#start && (this.#low > 0 || events.some(({ event }) => HAS_IT.has(event.kind)))) {
      this.#start = undefined
      dropStart(this.session)
    }
    if (this.#start && queue) waits(this.session, queue)
    if (this.server === 'cloud' && queue) {
      seesStopped(this.session, queue)
      seesQueue(this.session, queue)
    }
    this.#asksWhy(queue)
    const row = knownSession(this.session)?.row
    const over = hasEnded(this.server, row?.state)
    // The kept part says how things stood then. A turn or a question of then is not offered now.
    const then = this.#kept
    const prompts = this.#questions.still(over || then ? EMPTY.prompts : this.#store.prompts, row)
    const last = turns.at(-1)
    const turn = currentTurn ?? last
    const input = {
      events: events.slice(from),
      partials: partials as { id: string; text: string; parent?: string }[],
      prompts: prompts.length,
      turn: !turn || ((over || then) && currentTurn) ? undefined : { state: turn.state, error: currentTurn ? undefined : last?.error },
      ended: phase.kind === 'ended' ? phase.error.message : undefined,
    }
    if (this.#low > 0 || turn || phase.kind === 'ended' || events.some(({ event }) => AT_WORK.has(event.kind))) this.#begins = false
    const at = performance.now()
    this.#view.update(input, useSettings.getState().replies, at)
    const { drafts, wakeAt } = this.#view.streaming(at)
    clearTimeout(this.#timer)
    if (wakeAt !== null) this.#timer = setTimeout(this.#schedule, Math.max(wakeAt - at, 0))

    const was = this.snapshot.getState()
    const status = sessionStatus(input)
    this.snapshot.setState({
      ...this.#rows(drafts, over ? { cut: !!currentTurn || this.#timeline.inTurn } : undefined),
      // Nobody hears an answer in one that ended.
      prompts: over || then ? EMPTY.prompts : this.#asked(prompts),
      queue: queue ? (this.#leaving(queue, row?.state) ?? this.#waiting(queue)) : EMPTY.queue,
      // A server can say all of it again (`sessionLive`). What did not change stays the same object.
      requests: over ? EMPTY.requests : replaceEqualDeep(was.requests, this.#store.requests),
      actions: this.#store.actions.length ? replaceEqualDeep(was.actions, this.#store.actions) : EMPTY.actions,
      lost: this.#timeline.lost.length && !then ? this.#timeline.lost : EMPTY.lost,
      commands: this.#timeline.commands.length ? this.#timeline.commands : EMPTY.commands,
      phase,
      turn: over || then ? undefined : currentTurn && (was.turn?.id === currentTurn.id ? was.turn : { id: currentTurn.id, startedAt: currentTurn.startedAt }),
      ended: then ? was.ended : currentTurn && !over ? was.ended : last?.id,
      kept: then || undefined,
      starts: this.#begins || undefined,
      status: status?.label === was.status?.label && status?.detail === was.status?.detail ? was.status : status,
      loaded: was.loaded || this.#kept || phase.kind !== 'catchingUp',
      from: this.#from,
      stuck: this.#stuck || undefined,
    })
    if (!was.loaded && this.#seen) this.#picture()
    this.#serve()
  }

  /** With any server: a question can end with no event for it. */
  readonly #questions = new OpenQuestions(
    () => core(this.server).call('getSession', { session: this.session }).then(({ prompts }) => prompts.map(({ requestId }) => requestId)),
    () => this.#schedule(),
  )

  #queued = 0
  /** A cloud queue that is empty at once: its last message began, or the session ended. Only the row says which. */
  #asksWhy(queue: readonly QueuedMessage[] | undefined) {
    const had = this.#queued
    this.#queued = queue?.length ?? 0
    if (this.server !== 'cloud' || !had || this.#queued) return
    const same = samePerson()
    core('cloud').call('getSession', { session: this.session }).then(
      ({ row }) => same() && hasEnded('cloud', row.state) && takeRow('cloud', row),
      // The list tells it, a little later.
      () => {},
    )
  }

  /** The server empties the queue of a start that fails a moment before it says that it failed. Until then it stays as it
   *  was, less what the person took away: from there the messages go among the rows. */
  #leaving(queue: readonly QueuedMessage[], state: string | undefined): readonly QueuedMessage[] | undefined {
    const was = this.snapshot.getState().queue
    if (!this.#start || state !== 'starting' || queue.length > 0 || was.length === 0) return void (this.#emptied = undefined)
    const now = performance.now()
    this.#emptied ??= now
    if (now - this.#emptied >= FAILS_SOON) return undefined
    setTimeout(this.#schedule, FAILS_SOON)
    const kept = new Set(this.#start.waiting?.map(({ turn }) => turn))
    return was.filter(({ turn }) => kept.has(turn))
  }

  #queue: readonly QueuedMessage[] = EMPTY.queue
  /** The same list while nothing changed, so that nothing draws for it. */
  #waiting(queue: readonly QueuedMessage[]): readonly QueuedMessage[] {
    return (this.#queue = replaceEqualDeep(this.#queue, withoutGoing(this.session, queue)))
  }

  #prompts: readonly Prompt[] = []
  /**
   * What the server offers for a prompt whose agent has a rule to save. A prompt that opens while the session is on
   * screen is made here from its event, and "always allow" is only the server's to offer.
   */
  readonly #offers = new Map<string, PromptOption[] | undefined>()
  #offer(request: string) {
    if (this.#offers.has(request)) return
    this.#offers.set(request, undefined)
    core(this.server).call('getSession', { session: this.session }).then(
      ({ prompts }) => {
        const options = prompts.find(({ requestId }) => requestId === request)?.options
        if (!options || this.#closed) return
        this.#offers.set(request, options)
        this.#prompts = this.#prompts.map((one) => (one.requestId === request ? { ...one, options } : one))
        this.#schedule()
      },
      // It can still be allowed once.
      () => {},
    )
  }

  /** A prompt can come before the event that says what it asks. */
  #asked(prompts: readonly OpenPrompt[]): readonly Prompt[] {
    for (const { requestId, options } of prompts) if (this.#timeline.ask(requestId)?.saves && !options.some(({ decision }) => decision === 'allowAlways')) this.#offer(requestId)
    const same = prompts.length === this.#prompts.length && prompts.every(({ requestId }, at) => requestId === this.#prompts[at]!.requestId && this.#prompts[at]!.ask === this.#timeline.ask(requestId))
    if (!same) this.#prompts = prompts.map((prompt) => ({ ...prompt, options: this.#offers.get(prompt.requestId) ?? prompt.options, ask: this.#timeline.ask(prompt.requestId) }))
    // What it asks is in a part that is not here: its card waits for that, for it says too little without.
    if (this.#from > 0 && !this.#stuck && this.#prompts.some(lacks)) {
      this.#want((live) => live.prompts.length === this.#prompts.length)
      return this.#prompts.filter((one) => !lacks(one))
    }
    return this.#prompts
  }

  /** A delta does not say whether its item is an answer or a thought. Its final event does. */
  #rows(drafts: { id: string; parent?: string; text: string }[], over?: { cut: boolean }): { rows: readonly Row[]; settled: readonly Row[] } {
    const { rows, says } = over ? overRows(this.#timeline.rows, over.cut) : { rows: this.#timeline.rows, says: [] }
    if (!over && drafts.length === 0 && this.#sending.length === 0 && !this.#start) return { rows, settled: rows }
    // A draw can come with no new words (the reveal's clock, another item). What says the same stays the same object.
    const before = this.#drafts
    this.#drafts = new Map()
    const drawn = (id: string, text: string): Row => {
      const had = before.get(id)
      const row: Row = had?.kind === 'text' && had.text === text && had.streaming === !over ? had : { kind: 'text', key: `item:${id}`, text, streaming: !over }
      this.#drafts.set(id, row)
      return row
    }
    const under = drafts.filter(({ parent }) => parent !== undefined)
    const settled = under.length === 0 ? rows : rows.map((row) => {
      const mine = row.kind === 'tool' ? under.filter(({ parent }) => parent === row.id) : []
      return row.kind === 'tool' && mine.length > 0 ? { ...row, children: [...row.children, ...mine.map(({ id, text }) => drawn(id, text))] } : row
    })
    const next = [...settled]
    for (const { id, text, parent } of drafts) if (parent === undefined) next.push(drawn(id, text))
    next.push(...says, ...this.#started())
    for (const [id, { text, state, error, attachments, files, queues }] of this.#sending) {
      // It is in the list of what waits (features/session/components/Queue.tsx).
      if (state === 'held' || state === 'back' || (queues && state === 'sending')) continue
      next.push({ kind: 'user', key: `sent:${id}`, ...wordsOf(text), images: attachments.map((_, at) => ({ type: files?.[at]?.type ?? '', name: files?.[at]?.name })), sending: state === 'sent' ? 'sending' : state, error })
    }
    const was = this.snapshot.getState()
    // An ended session makes its rows anew, each the same as before.
    const kept = over && sameRows(was.settled, settled) ? was.settled : settled
    return { rows: was.settled === kept && sameRows(was.rows, next) ? was.rows : next, settled: kept }
  }

  #first: { of?: CloudStart; failed?: boolean; rows: Row[] } = { rows: [] }
  /** The first message, and after a failed start those that waited for it. Until then these are in the queue. */
  #started(): Row[] {
    const of = this.#start
    const failed = knownSession(this.session)?.row.state === 'failed'
    if (this.#first.of === of && this.#first.failed === failed) return this.#first.rows
    const rows = of ? [said(FIRST_ONE, of.start.args.text ?? '', of.start.by === 'core' ? of.start.args.attachments?.length : 0), ...(failed ? (of.waiting ?? []).map(({ turn, text }) => said(turn, text)) : [])] : []
    return (this.#first = { of, failed, rows }).rows
  }

  #drafts = new Map<string, Row>()

  /** One of them waits for older events of its own. */
  #wanting = false
  #want(enough: Goal['enough'], idle = false) {
    if (this.#wanting) return
    this.#wanting = true
    this.#goals.add({ enough, step: STEP, idle, done: () => (this.#wanting = false) })
  }

  /** A sent message's own event takes its place, with the same key, so it does not blink. */
  #match(events: readonly StoredEvent[]) {
    const fresh = events.slice(this.#matched)
    // A change to something that is not here, from another window or from the queue: it is read, so that both show.
    const [read, other] = [true, false].map((is) => Math.min(...fresh.flatMap((event) => ((event.event.kind === 'read') === is ? (changes(event) ?? []) : []))))
    if (other! <= this.#from) this.#want(({ from }) => from < other!)
    // Most often it is the message that began the turn, and nothing shows of that: no picture waits for it.
    else if (read! <= this.#from) this.#want(({ from }) => from < read!, true)
    this.#meet(fresh, events)
    this.#matched = events.length
  }

  /** `among`: where the message is that a turn's start names. */
  #meet(fresh: readonly StoredEvent[], among = fresh) {
    const first = this.#start && fresh.find(({ event }) => event.kind === 'user')
    if (first) this.#timeline.alias(first.seq, `sent:${FIRST_ONE}`)
    for (const { event } of fresh) if (event.kind === 'turnStart') dropWaited(this.session, String(event.turnId))
    if (this.#sending.length === 0) return
    for (const event of fresh) {
      const id = arrived(event, this.#sending)
      if (id === undefined) continue
      // Named by its turn's start: the message is the one said just before it.
      const said = event.event.kind === 'turnStart' ? among.findLast((one) => one.seq < event.seq && one.event.kind === 'user') : event
      if (said && (said.seq > this.#timeline.seq || said.seq <= this.#from)) this.#timeline.alias(said.seq, `sent:${id}`)
      this.#sending = this.#sending.filter(([one]) => one !== id)
      discardMessage(id)
    }
  }

  /** Whether a view shows it. */
  look(seen: boolean) {
    this.#seen = seen
    this.#drawn = false
    clearTimeout(this.#showing)
    if (!seen) return clearTimeout(this.#timer)
    this.fresh()
    if (this.snapshot.getState().loaded) this.#picture()
  }

  /** The view opens, or comes back as it was, in the next picture. What is older comes in above it after that. */
  #picture() {
    const shown = () => {
      if (!this.#seen) return
      this.#drawn = true
      this.#bring()
    }
    requestAnimationFrame(() => requestAnimationFrame(() => (this.#showing = setTimeout(shown))))
  }

  /** What came while nobody looked is in the snapshot after this. */
  fresh() {
    if (this.#behind) this.#draw()
  }

  /** The last event it has. */
  get after(): number {
    return this.#store.after
  }

  /** The person stopped the run: what streamed shows in full at once. */
  stopped() {
    this.#view.stop(performance.now())
    this.#schedule()
  }

  close() {
    this.#closed = true
    if (this.snapshot.getState().loaded && this.#store.phase.kind !== 'ended') keepTail(this.session, this.server, this.#shown())
    if (this.#store.after > 0 && this.#store.phase.kind !== 'ended') heads.set(this.session, this.#store.after)
    for (const { done } of this.#goals) done(false)
    this.#goals.clear()
    this.#watch?.end()
    this.#unsent()
    this.#going()
    for (const stop of this.#starting) stop()
    this.#frame?.()
    clearTimeout(this.#timer)
    this.#questions.end()
  }
}

function rowsOf(events: readonly StoredEvent[]): readonly Row[] {
  const timeline = new Timeline()
  timeline.read(events)
  return timeline.rows
}

/** `users`: views that show it. `kept`: views that are hidden and come back (`keepLive`). */
const open = new Map<string, { live: Live; users: number; kept: number }>()
/** Closed sessions that stay live, the oldest first: going back to one shows it at once. */
const warm: string[] = []
const WARM = 4
/** The kept ones count as warm too. */
const tooMany = () => warm.length > Math.max(WARM - [...open.values()].filter(({ kept, users }) => kept > 0 && users === 0).length, 0)

function acquire(session: string, server: CoreServerName): Live {
  let entry = open.get(session)
  if (entry && entry.live.server !== server) {
    entry.live.close()
    entry = undefined
  }
  if (!entry) {
    open.set(session, (entry = { live: new Live(session, server), users: 0, kept: 0 }))
    // Nobody holds it yet. A view that never comes on screen leaves nothing behind.
    rest(session)
  } else if (near === session) {
    // Its view comes now, so from here on it lives as every other.
    near = undefined
    rest(session)
  }
  return entry.live
}

/** The one session that is read because the person may open it next. It is in `open`, and in no way kept. */
let near: string | undefined
/** How long the pointer rests on a row before its session is read, in ms: one that only passes reads nothing. */
const RESTS = 150

/**
 * The person may open `session` next: the pointer is on its row, or (`now`) they press it. Its last part is read, one
 * session at a time. Answers what lets go of it. It only reads what is stored, which wakes no machine, and it does not
 * mark the session as read: only the session on the screen does that (../start.ts).
 */
export function readAhead(session: string, now = false): () => void {
  const read = () => {
    const server = knownSession(session)?.server
    // Nexus's service takes a conversation that is watched as read.
    if (!server || server === 'nexus' || isStart(session) || open.has(session)) return
    drop()
    near = session
    const live = new Live(session, server)
    open.set(session, { live, users: 0, kept: 0 })
    void live.readBack(() => true, STEP)
  }
  const drop = (only?: string) => {
    if (!near || (only && near !== only)) return
    open.get(near)?.live.close()
    open.delete(near)
    near = undefined
  }
  if (now) read()
  const timer = now ? undefined : setTimeout(read, RESTS)
  return () => {
    clearTimeout(timer)
    drop(session)
  }
}

/** Closes the oldest of those that no view holds, once a new one had time to be held. */
function rest(session: string) {
  if (!warm.includes(session)) warm.push(session)
  setTimeout(() => {
    while (tooMany()) {
      const oldest = warm.shift()!
      const entry = open.get(oldest)
      if (entry && entry.users + entry.kept > 0) continue
      open.get(oldest)?.live.close()
      open.delete(oldest)
    }
  }, 1_000)
}

function hold(session: string) {
  const entry = open.get(session)
  if (!entry) return () => {}
  if (entry.users++ === 0) entry.live.look(true)
  cool(session)
  return () => {
    if (--entry.users > 0) return
    entry.live.look(false)
    if (entry.kept === 0 && open.get(session) === entry) rest(session)
  }
}
const cool = (session: string) => {
  const at = warm.indexOf(session)
  if (at >= 0) warm.splice(at, 1)
}

/** A view of it is hidden and comes back: it stays, and costs what the store takes in. Answers what lets go of it. */
export function keepLive(session: string): () => void {
  const entry = open.get(session)
  if (!entry) return () => {}
  entry.kept++
  cool(session)
  return () => {
    if (--entry.kept === 0 && entry.users === 0 && open.get(session) === entry) rest(session)
  }
}

// The cloud's sessions come over REST until its socket is on, and the two number events apart (src/shared/cloud-read).
useCloudOff.subscribe(({ reads }, was) => {
  if (reads === was.reads) return
  heads.clear()
  tails.clear()
  for (const { live } of open.values()) if (live.server === 'cloud') live.startOver()
})

onScopeReset(() => {
  for (const { live } of open.values()) live.close()
  open.clear()
  warm.length = 0
  heads.clear()
  // Closed above, each of them kept its part: it was the one before's.
  tails.clear()
  gone.clear()
  near = undefined
})

/** Reads the last part of a session into `tails`, unless it is open or there. Answers once it did, or could not. */
export async function readTail(session: string, server: CoreServerName): Promise<void> {
  if (server === 'nexus' || isStart(session) || open.has(session) || tails.has(session)) return
  watchGone()
  const same = samePerson()
  try {
    const { head } = await core(server).call('listSessionEvents', { session, after: 0, limit: 1 })
    if (!head) return
    const events = await readPart(server, session, Math.max(head - FIRST, 0), head)
    if (same() && !open.has(session)) keepTail(session, server, events)
  } catch {
    // It is read when it opens.
  }
}

/** A cloud session that the address names, on a page that just loaded: it is read beside the lists, not after them. */
export function readFirst(session: string) {
  if (!session.startsWith('cs_') || open.has(session)) return
  open.set(session, { live: new Live(session, 'cloud'), users: 0, kept: 0 })
  rest(session)
}

const NONE = createStore(() => EMPTY)

/** What shows of a start that no server has named yet (./starts.ts). Nothing is asked of a server. */
const begun = new WeakMap<Begun, StoreApi<LiveSession>>()
const texts = new Map<string, { rows: readonly Row[]; of: string }>()
function ofStart(id: string): StoreApi<LiveSession> {
  const one = useStarts.getState()[id]
  if (!one) return NONE
  let store = begun.get(one)
  if (!store) {
    // The same rows while its words are the same, whatever else is said of it.
    const of = JSON.stringify([one.text, one.files, one.rest])
    let had = texts.get(id)
    if (had?.of !== of) texts.set(id, (had = { of, rows: [said(FIRST_ONE, one.text, one.files), ...(one.rest ?? []).map((text, at) => said(`rest:${at}`, text))] }))
    begun.set(one, (store = createStore(() => ({ ...EMPTY, rows: had.rows, starts: true, loaded: true, phase: { kind: 'live' as const } }))))
  }
  return store
}

/** Reads one live session. `select` must answer a stable value, as in every store: `useLive(id, (s) => s.prompts)`. */
export function useLive<T>(session: string, select: (live: LiveSession) => T): T {
  const server = useServerOf(session)
  const begins = isStart(session)
  // It draws again with each word about it.
  useStarts((all) => (begins ? all[session] : undefined))
  const live = server && !begins ? acquire(session, server) : undefined
  useEffect(() => (live ? hold(live.session) : undefined), [live])
  return useStore(live ? live.snapshot : begins ? ofStart(session) : NONE, select)
}

/** What a live session shows now, for a command. Undefined when it is not open. */
export const liveNow = (session: string): LiveSession | undefined => {
  const live = open.get(session)?.live
  live?.fresh()
  return live?.snapshot.getState()
}
/**
 * Reads older events of an open session until `enough`, or until all are here, and answers the session as it is then.
 * Undefined: they did not come, or nobody has the session open any more.
 */
export async function readBack(session: string, enough: (live: LiveSession) => boolean = () => false, { step = HURRY, signal }: { step?: number; signal?: AbortSignal } = {}): Promise<LiveSession | undefined> {
  const live = open.get(session)?.live
  if (!live) return undefined
  const letGo = keepLive(session)
  try {
    return (await live.readBack(enough, step, signal)) ? live.snapshot.getState() : undefined
  } finally {
    letGo()
  }
}
/**
 * The message to show when `session` opens, because it was picked somewhere else, and the words to mark in it.
 * `at`: its number, or a part of what it says (Gateway's search tells that), and then how many `later` messages say it too.
 */
export const useWantedMessage = scopedStore<{ session?: string; at: number | string; later?: number; words: string }>(() => ({ at: 0, words: '' }))
/** The key of the row at that place, once the session is read back that far. */
export async function rowAt(session: string, at: number | string, later = 0): Promise<string | undefined> {
  if (typeof at === 'string') {
    const live = await readBack(session, ({ rows }) => rowSaying(rows, at, later) !== undefined)
    return live && rowSaying(live.rows, at, later)
  }
  await readBack(session, (live) => live.from < at)
  return open.get(session)?.live.rowAt(at)
}
/** Reads on while the session is on the screen, as far as a session is read when nobody asks. */
export function readOn(session: string, signal: AbortSignal) {
  const live = open.get(session)?.live
  void live?.readBack(() => live.held >= IDLE, STEP, signal)
}

/** Whether what is counted over the rows counts the whole session. */
export const wholeness = (live: LiveSession) => (live.stuck ? 'failed' : live.loaded && live.from === 0 ? 'whole' : 'reading')

/** Whether all of the session is here. It asks for it while `on`. */
export function useWhole(session: string, on = true): 'reading' | 'whole' | 'failed' {
  const state = useLive(session, wholeness)
  useEffect(() => {
    if (!on || state !== 'reading') return
    const stop = new AbortController()
    void readBack(session, undefined, { signal: stop.signal })
    return () => stop.abort()
  }, [session, on, state])
  return state
}

/** The last event of a session that is open. Undefined until its events are here: then an old message with the same words would pass for a new one. */
export const lastSeen = (session: string): number | undefined => {
  const now = liveNow(session)
  return now?.loaded && !now.kept ? open.get(session)?.live.after : undefined
}
/** What streamed shows in full at once. */
export const openAgain = (session: string) => open.get(session)?.live.openAgain()
export const settleLive = (session: string) => open.get(session)?.live.stopped()
