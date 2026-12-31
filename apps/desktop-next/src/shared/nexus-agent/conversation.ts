import type { Delta, EventBody, OpenPrompt, QueuedMessage, SessionRow, StoredEvent } from '../nexus-kit/protocol/types'
import { list, num, obj, str } from '../rest/read'
import { type NexusCard, type Seen, seenOf, type Write, type WriteState } from './cards'
import { asFind, findOf, STEP, WRITE_FEATURE, WRITE_TOOL } from './words'
import { cardEvent, notice, type Said, saidOf, seenId } from './events'
import type { Sent } from './book'
import { askOf } from './context'

// One conversation with Nexus, as a session of the core protocol: its events with a `seq`, the answer that streams, the
// writes that wait and the messages that wait. It lives as long as the app runs. The service keeps the words.

export interface Told {
  events?: StoredEvent[]
  delta?: Delta
  queue?: true
  /** The prompts, the turn or the title changed. */
  live?: true
}

export interface Waiting extends QueuedMessage {
  key: string
  /** Since when, by the service's clock, in ms. */
  at?: number
}

/** Clocks that differ by less are the same. */
export const SAME_CLOCK_MS = 3_000

/**
 * Whether this turn of the service is the question that went out with these words and this key. A service that keeps keys
 * says so by the key. One from before that has none: then the words and the time say it.
 */
export const isAsked = (turn: Record<string, unknown>, { key, words, since }: { key: string; words: string; since: number }) =>
  turn.role === 'user' && (str(turn.key) ? turn.key === key : str(turn.text) === words && Date.parse(str(turn.at)) >= since)

const title = (text: string) => {
  const line = (findOf(text) ?? text).split('\n').map((one) => one.trim()).find(Boolean)?.replace(/\s+/g, ' ') ?? ''
  return line.length > 80 ? `${line.slice(0, 79).trimEnd()}…` : line
}

export class Conversation {
  readonly events: StoredEvent[] = []
  turn: { id: string; startedAt: string; stop: AbortController } | undefined
  streamed: { id: string; text: string } | undefined
  readonly writes = new Map<string, { write: Write; state: WriteState }>()
  queue: Waiting[] = []
  title = ''
  model: string | undefined
  createdAt: string
  updatedAt: string
  /** When a person last did something, by the service's list or by what was sent here. */
  actedAt: string
  unread = false
  /** The service lists it as archived: it can be read and deleted, and takes no more messages. */
  archived = false
  costUsd = 0
  /** How the last turn ended. */
  failed: string | undefined
  /** The turns of the service that the events tell of. */
  known = 0
  /** How many it has after the last answer is not known. */
  uncounted = false
  /** What the service had at the last look. */
  asked: readonly Record<string, unknown>[] = []
  /** The service was asked for it once. */
  loaded = false
  /** The keys of stopped questions whose answer was left out. Each leaves out one. */
  readonly #leftOut = new Set<string>()
  /** The turns that were asked from this app and stand in the events. */
  readonly told = new Set<string>()
  /** Questions in the events that nobody here is known to have asked, by their place among the service's turns. */
  #strangers = new Set<number>()
  /** How many of the service's turns are before the ones it tells. */
  #before = 0
  readonly #tell: (told: Told) => void

  constructor(readonly id: string, now: string, tell: (told: Told) => void) {
    this.createdAt = this.updatedAt = this.actedAt = now
    this.#tell = tell
  }

  get head(): number {
    return this.events.length
  }

  add(events: readonly EventBody[], at: string, turn?: string) {
    if (events.length === 0) return
    const stored = events.map((event, n): StoredEvent => ({ seq: this.head + n + 1, at, turn: turn ?? null, event }))
    this.events.push(...stored)
    this.updatedAt = at
    this.#tell({ events: stored })
  }

  begin(text: string, turn: string, stop: AbortController, at: string) {
    if (!this.title) this.title = title(text)
    this.told.add(turn)
    this.turn = { id: turn, startedAt: at, stop }
    this.failed = undefined
    this.actedAt = at
    this.#look = findOf(text) === undefined ? undefined : { seen: [] }
    this.add([{ kind: 'user', text } as EventBody, { kind: 'turnStart', turnId: turn } as EventBody], at, turn)
    this.#tell({ live: true })
  }

  /** Nexus looks for work: what it saw so far, and what it does now. Undefined: it answers a question. */
  #look: { seen: Seen[]; now?: string } | undefined
  #looks(more: { seen?: Seen[]; now?: string }, at: string) {
    if (!this.turn || !this.#look) return
    const { now } = this.#look
    this.#look = { seen: more.seen ?? this.#look.seen, now: more.now }
    if (more.seen || now !== more.now) this.add([cardEvent(seenId(this.turn.id), { type: 'seen', ...this.#look })], at, this.turn.id)
  }
  /** It has read, and a model thinks about it. */
  thinks(at: string) {
    if (this.#look?.now) this.#looks({ now: 'Looking for what needs your input…' }, at)
  }
  saw(seen: unknown, at: string) {
    const [one] = seenOf([seen])
    if (one && this.#look) this.#looks({ seen: [...this.#look.seen, one].slice(0, 4), now: 'Looking for what needs your input…' }, at)
  }

  #steps = 0
  /** The step under way, as a call that runs. */
  #step: string | undefined
  step(line: string, at: string) {
    if (!this.turn || !line.trim()) return
    if (this.#look) return this.#looks({ now: `${line.trim()}…` }, at)
    this.#endStep(at)
    this.#step = `${this.turn.id}:s${this.#steps++}`
    this.add([{ kind: 'tool', id: this.#step, name: STEP, input: { description: line.trim() }, parent: null } as EventBody], at, this.turn.id)
  }
  #endStep(at: string) {
    if (this.#step) this.add([{ kind: 'toolResult', id: this.#step, output: '', isError: false, truncated: false, parent: null } as EventBody], at, this.turn?.id)
    this.#step = undefined
  }

  stream(delta: string, at: string) {
    if (!this.turn) return
    this.#endStep(at)
    if (this.#look?.now) this.#looks({ now: 'Choosing what I can take on…' }, at)
    this.streamed ??= { id: `${this.turn.id}:0`, text: '' }
    const offset = this.streamed.text.length
    this.streamed.text += delta
    this.#tell({ delta: { id: this.streamed.id, text: delta, offset, kind: 'text' } as Delta })
  }

  take(said: Said, at: string, turn?: string) {
    this.add(said.events, at, turn)
    this.costUsd += said.costUsd ?? 0
    for (const write of said.writes) this.ask(write, at)
  }

  /** A write waits for the person. */
  ask(write: Write, at: string) {
    if (this.writes.has(write.card)) return
    this.writes.set(write.card, { write, state: 'waiting' })
    this.add([{ kind: 'approval', requestId: write.card, toolUseId: write.card, tool: WRITE_TOOL, input: { ...write }, description: null, suggestions: [], feature: WRITE_FEATURE } as unknown as EventBody], at)
    this.#tell({ live: true })
  }

  /** It no longer waits. What came of it takes the place of its line. */
  settle(card: string, state: WriteState, at: string, more: Partial<Extract<NexusCard, { type: 'write' }>> = {}) {
    const found = this.writes.get(card)
    if (!found) return
    const waited = found.state === 'waiting'
    found.state = state
    const allowed = state === 'written' || state === 'held' || state === 'running'
    this.add([...(waited ? [{ kind: 'approvalResolved', requestId: card, decision: allowed ? 'allow' : 'deny' } as EventBody] : []), cardEvent(card, { type: 'write', write: found.write, state, ...more })], at)
    this.#tell({ live: true })
  }

  /** `error`: why it failed. Words that streamed and have no event of their own yet stay. */
  end(status: 'completed' | 'interrupted' | 'error', at: string, { costUsd, error }: { costUsd?: number; error?: string } = {}) {
    const { turn } = this
    if (!turn) return
    this.#endStep(at)
    if (this.#look?.now) this.#looks({}, at)
    this.#look = undefined
    const partial = this.streamed
    this.streamed = undefined
    if (partial?.text.trim() && !this.events.some(({ event }) => event.kind === 'text' && event.id === partial.id)) this.add([{ kind: 'text', id: partial.id, text: partial.text, parent: null } as EventBody], at, turn.id)
    this.failed = status === 'error' ? error : undefined
    this.turn = undefined
    this.add([{ kind: 'turnEnd', turnId: turn.id, status, durationMs: Math.max(0, Date.parse(at) - Date.parse(turn.startedAt)), ...(costUsd !== undefined && { costUsd }), ...(error && { error }) } as EventBody], at, turn.id)
    this.#tell({ live: true })
  }

  setQueue(queue: Waiting[]) {
    if (JSON.stringify(queue) === JSON.stringify(this.queue)) return
    this.queue = queue
    this.#tell({ queue: true })
  }

  /** Another tab asked this, and its answer was here before that news: it stands in the events, and gets its name now. */
  knows({ key, text, at, turn }: Sent): boolean {
    const words = askOf(text, []).message.trim()
    const place = this.asked.findIndex((one, n) => this.#strangers.has(n) && isAsked(one, { key, words, since: at - SAME_CLOCK_MS }))
    if (place < 0) return false
    this.#strangers.delete(place)
    this.told.add(turn)
    return true
  }

  /** These are in this copy already, or come into it now. */
  count(turns: readonly unknown[]) {
    this.asked = turns.map(obj)
    this.known = turns.length
  }

  /** Of a long conversation the service tells only the latest turns. What this copy has ends where its last turn is now. */
  slide(turns: readonly unknown[]) {
    const last = this.asked.at(-1)
    const at = last ? turns.map(obj).findLastIndex((turn) => turn.role === last.role && turn.at === last.at && turn.text === last.text) : -1
    const by = this.known - (at + 1)
    if (at < 0 || by <= 0) return
    this.known -= by
    this.#before += by
    this.#strangers = new Set([...this.#strangers].map((place) => place - by).filter((place) => place >= 0))
  }

  /** The turns the service has and this copy does not. `now`: a write that expired since is not asked again. `asked`: what
   * went out from here. One that is in the events already gets its answer, and its words do not show twice. Answers the keys
   * of those that the service has. */
  read(turns: readonly unknown[], now: number, asked: readonly Sent[] = []): string[] {
    const found: string[] = []
    const fresh = turns.slice(this.known)
    this.count(turns)
    let open: string | undefined
    /** Its words stood in the events before this look. */
    let there = false
    /** The person stopped this one: its answer, which came all the same, stays out. */
    let stopped = false
    const end = (at: string) => {
      if (open && open === this.turn?.id) this.end('completed', at)
      else if (open && !there) this.add([{ kind: 'turnEnd', turnId: open, status: stopped ? 'interrupted' : 'completed' } as EventBody], at, open)
      open = undefined
    }
    fresh.forEach((one, n) => {
      const turn = obj(one)
      const at = Number.isNaN(Date.parse(str(turn.at))) ? new Date(now).toISOString() : str(turn.at)
      const id = `k${this.#before + this.known - fresh.length + n}`
      if (turn.role === 'user') {
        end(at)
        there = false
        const mine = asked.find((one) => !found.includes(one.key) && !this.#leftOut.has(one.key) && isAsked({ ...turn, at }, { key: one.key, words: askOf(one.text, []).message.trim(), since: one.at - SAME_CLOCK_MS }))
        if (mine) found.push(mine.key)
        if (mine?.stopped) this.#leftOut.add(mine.key)
        stopped = !!mine?.stopped
        if (mine && this.told.has(mine.turn)) {
          open = mine.turn
          there = true
          this.failed = undefined
          return
        }
        // From before a reload: it keeps its name, by which this app still waits for it.
        const place = this.known - fresh.length + n
        this.#strangers.delete(place)
        if (mine) this.told.add(mine.turn)
        else this.#strangers.add(place)
        open = mine?.turn ?? id
        if (!this.title) this.title = title(str(turn.text))
        this.add([{ kind: 'user', text: asFind(str(turn.text), this.#before + place === 0) } as EventBody, { kind: 'turnStart', turnId: open } as EventBody], at, open)
        return
      }
      if (turn.role !== 'assistant' || stopped) return
      if (turn.compaction) return this.add([notice('Nexus summarized the earlier messages to free up space.')], at)
      const said = saidOf(list(turn.messages).length ? turn.messages : [{ kind: 'answer', text: turn.text, model: turn.model, costUsd: num(turn.costUsd) }], open && this.told.has(open) ? open : id)
      const expired = said.writes.filter(({ expiresAt }) => expiresAt !== undefined && Date.parse(expiresAt) <= now)
      this.take({ ...said, writes: said.writes.filter((write) => !expired.includes(write)) }, at, open)
      for (const write of expired) this.add([cardEvent(write.card, { type: 'write', write, state: 'expired' })], at)
      this.#byPage(str(turn.text), at)
      end(at)
    })
    end(this.updatedAt)
    if (fresh.length) this.#tell({ live: true })
    return found
  }

  /** A write that was answered on its page: the service says what came of it in words only (render-tools.ts `laterText`). */
  #byPage(text: string, at: string) {
    for (const [card, { write, state }] of this.writes) {
      if (state !== 'waiting' || !write.summary) continue
      const is = (before: string, after = '') => text.startsWith(`${before}${write.summary}${after}`)
      if (is('Done after your approval in Nexus: ')) this.settle(card, 'written', at)
      else if (is('Sending after your approval in Nexus: ')) this.settle(card, 'running', at)
      else if (is('You declined ', ' in Nexus')) this.settle(card, 'declined', at)
      else if (is('The approval for ', ' expired')) this.settle(card, 'expired', at)
    }
  }

  prompts(): OpenPrompt[] {
    return [...this.writes.values()].filter(({ state }) => state === 'waiting').map(({ write }) => ({
      requestId: write.card,
      kind: 'ui',
      summary: write.summary,
      feature: WRITE_FEATURE,
      // Whoever cannot show the whole write can only say no.
      options: write.mayDecline ? [{ decision: 'deny', label: 'Decline' }] : [],
    }))
  }

  /** `canDelete`: the service deletes it for good when the person says so. */
  row(archived = this.archived, canDelete = false): SessionRow {
    const busy = this.turn !== undefined
    return {
      id: this.id, kind: 'chat', title: this.title || 'Nexus', state: this.failed ? 'failed' : 'running', busy, openPrompts: this.prompts().length, queued: this.queue.length,
      where: { kind: 'cloud' }, project: null, agent: 'nexus', model: null, archived, createdAt: this.createdAt, updatedAt: this.updatedAt, actedAt: this.actedAt, attentionAt: this.updatedAt,
      ...(this.failed && { lastTurn: { state: 'failed', error: this.failed } }),
      details: { status: busy ? 'running' : this.prompts().length ? 'waiting' : this.failed ? 'failed' : 'idle', provider: 'nexus', costUsd: this.costUsd },
      ...(canDelete && { canDelete }),
    } as SessionRow
  }
}
