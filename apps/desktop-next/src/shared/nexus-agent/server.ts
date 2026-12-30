import { type ErrorObject, type EventBody, OPERATIONS, PROTOCOL_VERSION, type SessionRow } from '../nexus-kit/protocol/types'
import { list, num, obj, str } from '../rest/read'
import type { Served } from '../served'
import { type AgentAnswer, type AgentCall, refusalOf } from './call'
import { consentOf, holdOf, safeUrl, type WriteState, writeOf } from './cards'
import { askOf, type ContextItem, contextOf, mentions } from './context'
import { type Book, inMemory, type Sent } from './book'
import { turnOfKey } from './words'
import { Conversation, isAsked, SAME_CLOCK_MS, type Told, type Waiting } from './conversation'
import { notice, saidOf } from './events'

// The core protocol on one side and the agent service on the other, so that a conversation with Nexus is a session like
// the others: the same list, transcript, message box and Needs input. It knows no Node, Electron or page: who has the
// person's token runs it. Once Gateway serves these sessions itself, it can go.
//
// The service keeps conversations in one of two ways, and says which by its list:
// - The list answers: several conversations, kept by the service until the person deletes them.
// - 404: it remembers one conversation for a while, in memory only, and forgets it after an hour without a message or
//   when it starts again. This device then remembers the conversation's id and none of its words. When the service has
//   forgotten, the session says so. It never passes for remembered.

/** What this device remembers of the one conversation. No words. */
export interface Keep {
  read(): string | undefined
  write(conversation: string | undefined): void
}

export interface NexusOptions {
  call: AgentCall
  keep: Keep
  /** What went out and waits, for an app whose tabs share it and that can be loaded again. Else it is in memory. */
  book?: Book
  version?: string
  /** Where the question was asked, which the service notes. */
  surface?: 'desktop' | 'web'
  /** This app can open Messages with a text, so Nexus may prepare one: a Mac. */
  texts?: boolean
  now?(): number
}

interface Peer {
  send(frame: object): void
  close(code: number): void
  /** By subscription: a session's id, or null for the list. */
  subs: Map<number, string | null>
}
type Args = Record<string, unknown>

class Refused extends Error {
  constructor(readonly error: ErrorObject) {
    super(error.message)
  }
}
const refuse = (type: ErrorObject['type'], code: string, message: string, nexus?: ErrorObject['nexus']): never => {
  throw new Refused({ type, code, message, ...(nexus && { nexus }) })
}

const OPERATION = new Set<string>(OPERATIONS.map(({ name }) => name))
const MAX_CHARS = 8_000
/** The service forgets after an hour. Looked at a little later, so that a late look finds it gone. */
const FORGETS_MS = 61 * 60_000
/** A conversation that was not used for this long is looked up before the next question. */
const STALE_MS = 2 * 60_000
/** A question counts as taken when the service has not refused it by then. */
const TAKEN_MS = 8_000
/** The greeting waits this long at most for the service's clock. */
const GREET_MS = 3_000
/** The service ends an answer after 110 s. What is not there a little later does not come. */
const ANSWERS_MS = 130_000
const LOOK_MS = 3_000
/** A service that keeps keys has a question as soon as it arrives. One that it does not know by then did not come through. */
const ARRIVES_MS = 15_000
/** A message that waited longer before a reload goes out only when the person says so. */
const FRESH_MS = 10 * 60_000
/** What ended without an answer is kept for so long. */
const KEPT_MS = 24 * 60 * 60_000
/** So many stopped questions are remembered. */
const MOST_STOPPED = 50
/** This app sends a question again by itself for 10 minutes. One that the service has from longer ago is another one. */
const AGAIN_MS = 15 * 60_000
/** What an `@` may name is read again after this. */
const NAMED_MS = 60_000
const LIST_MS = 2 * 60_000
/** The service was not reached. */
const RETRY_MS = 30_000
/** While a write waits, it can be answered on its page in the browser. */
const PAGE_MS = 20_000

/** The service tells at most so many of a conversation's latest turns. */
const MOST_TURNS = 200
/** It keeps at most 1,000 open conversations of a person. The archived ones come on top. */
const MOST_LISTED = 3_000
/** Archived ones too, so that the person can delete them. An older service lists only the others. */
const LIST = '/agent/conversations?limit=50&archived=true'
/** A list that is this new is not asked for again when the page starts to watch it. */
const LISTED_MS = 5_000

const GONE_KEPT = 'Nexus no longer has what is above this line.'
const EMPTY_KEPT = 'Nexus no longer has this session.'
const LATEST_ONLY = 'Only the latest messages are shown here. Nexus keeps the earlier ones.'
// Only where the service really forgets: while it keeps conversations, nobody sees these two.
const GONE = 'Nexus no longer has your earlier conversation. It keeps one for about an hour after your last message. This is a new start.'
const GONE_HERE = 'Nexus no longer has what is above this line. It keeps a conversation for about an hour after your last message.'

export class NexusServer implements Served {
  readonly #options: NexusOptions
  readonly #peers = new Set<Peer>()
  readonly #conversations = new Map<string, Conversation>()
  /** Archived from here. Once the service lists one as archived, the conversation says so itself. */
  readonly #archived = new Set<string>()
  /** Deleted from here. A list that was on its way brings none of them back. */
  readonly #deleted = new Set<string>()
  /** The answer to each change by its key: the client sends one again after a drop. */
  readonly #done = new Map<string, Promise<object>>()
  readonly #timers = new Map<string, ReturnType<typeof setTimeout>>()
  /** Whether the service keeps several conversations. Undefined: it has not said. */
  #many: boolean | undefined
  #listing: Promise<void> | undefined
  /** The service says by its key what came of a question. */
  #keyed = false
  /** All pages of its list were read once. After that the first page has what is new. */
  #listed = false
  #next = 1
  #over = false

  readonly #book: Book

  constructor(options: NexusOptions) {
    this.#options = options
    this.#book = options.book ?? inMemory()
    this.#book.heard(() => {
      this.#adopt()
      // Another tab may have had its answer before this one heard of the question: then nothing in the book tells of it.
      const { sent } = this.#book.read()
      for (const one of this.#conversations.values()) if (one.loaded && !one.turn && this.#isOpen(one) && !sent.some((each) => each.conversation === one.id && isOut(each))) void this.#sync(one)
    })
  }

  /** How far the service's clock is ahead. It says when a write expires, so a wrong clock here must not end one early. */
  #ahead = 0
  #now = () => (this.#options.now?.() ?? Date.now()) + this.#ahead
  #call: AgentCall = async (...asked) => {
    const answer = await this.#options.call(...asked)
    // The header has whole seconds, and a slow answer is no change of the clock.
    if (answer.ahead !== undefined && Math.abs(answer.ahead - this.#ahead) > SAME_CLOCK_MS) this.#ahead = answer.ahead
    return answer
  }
  #at = () => new Date(this.#now()).toISOString()

  /** One connection. Give it each frame of the app. */
  connect(send: (frame: string) => void, close: (code: number) => void): { receive(frame: string): void; end(): void } {
    const peer: Peer = { send: (frame) => this.#peers.has(peer) && send(JSON.stringify(frame)), close, subs: new Map() }
    this.#peers.add(peer)
    return {
      receive: (text) => void this.#receive(peer, text),
      end: () => void this.#peers.delete(peer),
    }
  }

  /** Another person, or the app ends. */
  end() {
    this.#over = true
    for (const timer of this.#timers.values()) clearTimeout(timer)
    this.#timers.clear()
    for (const { turn } of this.#conversations.values()) turn?.stop.abort()
    this.#peers.clear()
  }

  async #receive(peer: Peer, text: string) {
    let frame: Args
    try {
      frame = obj(JSON.parse(text))
    } catch {
      return peer.close(1002)
    }
    if (frame.hello) {
      if (obj(frame.hello).protocol !== PROTOCOL_VERSION) {
        peer.send({ error: { type: 'invalid_request_error', code: 'protocol_unsupported', message: 'This version of the protocol is not known here.' } })
        return peer.close(1008)
      }
      // The page counts down by this clock, so it is known before the greeting.
      if (this.#many === undefined) await Promise.race([this.#list(), new Promise((done) => setTimeout(done, GREET_MS))])
      return peer.send({
        hello: {
          protocol: PROTOCOL_VERSION, server: { kind: 'gateway', version: this.#options.version ?? 'nexus-agent', connection: `nx_${this.#next++}` }, features: ['sessions'],
          limits: { frameBytes: 1_048_576, pingIntervalMs: 60_000, quietTimeoutMs: 150_000, reconnectBaseMs: 500, reconnectMaxMs: 30_000 }, now: this.#at(),
        },
      })
    }
    const { id, call, args } = frame
    if (typeof id !== 'number' || typeof call !== 'string') return
    try {
      // Asked for by name before the list, such as a message that waited since the last run.
      if (typeof obj(args).session === 'string' && this.#many === undefined && !this.#conversations.has(str(obj(args).session))) await this.#list()
      const after: (() => void)[] = []
      const ok = await this.#answer(peer, call, obj(args), after)
      peer.send({ id, ok })
      after.forEach((run) => run())
    } catch (error) {
      peer.send({ id, error: error instanceof Refused ? error.error : { type: 'server_error', code: 'internal', message: "Nexus couldn't do that." } })
    }
  }

  /** `after`: what goes out once the answer has. */
  #answer(peer: Peer, call: string, args: Args, after: (() => void)[]): object | Promise<object> {
    const session = () => this.#conversations.get(str(args.session)) ?? refuse('not_found', 'session_not_found', 'This conversation is no longer available.')
    const once = (run: () => Promise<object> | object): Promise<object> => {
      const key = `${call}:${str(args.idempotencyKey)}`
      const had = this.#done.get(key)
      if (had) return had
      const made = Promise.resolve().then(run)
      this.#done.set(key, made)
      // A refusal is not an answer to keep: the same change may go through later.
      made.catch(() => this.#done.delete(key))
      if (this.#done.size > 500) this.#done.delete(this.#done.keys().next().value!)
      return made
    }
    switch (call) {
      case 'ping':
        return { now: this.#at() }
      case 'watchSessions': {
        const sub = this.#next++
        peer.subs.set(sub, null)
        // The greeting has just asked, when this is the start of a connection.
        const asked = this.#now() - this.#askedAt < LISTED_MS
        after.push(() => void (asked && !this.#listing ? Promise.resolve() : this.#list()).then(() => peer.send({ event: 'sessionsChanged', sub, payload: { reset: true, more: false, rows: this.#rows(), removed: [] } })))
        return { sub }
      }
      case 'listSessions':
        return this.#list().then(() => ({ rows: this.#rows(), next: null }))
      case 'getSession': {
        const found = session()
        return this.#load(found).then(() => ({ row: this.#row(found), prompts: found.prompts(), turn: turnOf(found) }))
      }
      case 'listSessionEvents': {
        const found = session()
        const from = num(args.after) ?? 0
        return this.#load(found).then(() => ({ events: found.events.slice(from, from + (num(args.limit) ?? 200)), head: found.head }))
      }
      case 'watchSession': {
        const found = session()
        return this.#load(found).then(() => {
          const from = num(args.after) ?? 0
          if (from > found.head) refuse('invalid_request_error', 'seq_ahead', 'The session has fewer events than that.')
          const sub = this.#next++
          peer.subs.set(sub, found.id)
          const { head } = found
          after.push(() => {
            // Many events go in parts, so no frame is too large.
            for (let at = from; at < found.head; at += 100) peer.send({ event: 'sessionEvents', sub, payload: { session: found.id, events: found.events.slice(at, at + 100) } })
            peer.send({ event: 'sessionLive', sub, payload: liveOf(found) })
            this.#read(found)
            this.#watchTime(found)
          })
          return { sub, head }
        })
      }
      case 'unwatch':
        peer.subs.delete(num(args.sub) ?? -1)
        return {}
      case 'createSession':
        return once(() => this.#create(str(args.text), str(args.idempotencyKey)))
      case 'sendSessionMessage':
        return once(() => this.#send(session(), str(args.text), str(args.idempotencyKey)))
      case 'interruptSession': {
        const found = session()
        // What waits is the person's to send once they stopped.
        const stop = found.turn?.stop ?? this.#asking.get(found.id)
        stop?.abort()
        return this.#write(found, { line: (line) => line.map((one) => ({ ...one, held: true })), sent: (one) => (one.conversation === found.id && isOut(one) ? { ...one, stopped: true } : one) }).then(() => ({}))
      }
      case 'changeQueuedMessage':
        return once(() => this.#queued(session(), str(args.message), obj(args.change)))
      case 'answerSessionPrompt':
        return once(() => this.#decide(session(), str(args.requestId), str(args.decision), str(args.message)))
      case 'updateSession':
        return once(() => this.#update(session(), args))
      case 'addSessionCard':
        return once(() => {
          const card = obj(args.card)
          // What stays of a voice call. The service keeps none, so it is here until the app closes, as in today's app.
          if (card.kind !== 'voiceCall' || !str(card.length) || !Array.isArray(card.done) || !Array.isArray(card.turns)) refuse('invalid_request_error', 'not_supported', 'Nexus keeps only the card of a voice call.')
          session().add([card as unknown as EventBody], this.#at())
          return {}
        })
      case 'deleteSession':
        return once(async () => (await this.#delete(session()), {}))
      case 'configureSession':
        return once(() => {
          const found = session()
          if (str(args.agent) && args.agent !== 'nexus') refuse('invalid_request_error', 'agent_fixed', 'A conversation with Nexus stays with Nexus. Start a new session for another agent.')
          // One model answers in all of them (`nexus.setModel`).
          if (str(args.model)) refuse('invalid_request_error', 'model_fixed', 'The model is one setting for all sessions with Nexus.')
          return { row: this.#row(found) }
        })
      case 'compactSession':
        return once(async () => {
          const found = session()
          const { status, body } = await this.#call('POST', `/agent/conversations/${encodeURIComponent(found.id)}/compact`, {})
          if (!good(status)) this.#refused({ status, body })
          if (obj(body).compacted !== true) refuse('invalid_request_error', 'nothing_to_compact', 'There is nothing to summarize yet.')
          await this.#sync(found)
          return {}
        })
      default:
        return refuse('invalid_request_error', OPERATION.has(call) ? 'not_supported' : 'unknown_operation', "A conversation with Nexus can't do this.")
    }
  }

  #refused(answer: AgentAnswer): never {
    const { code, words } = refusalOf(answer)
    const { status } = answer
    if (status === 429) return refuse('rate_limit_error', code || 'rate_limited', words, { retryAfterMs: 5_000 })
    const type = status === 401 ? 'authentication_error' : status === 403 ? 'permission_error' : status === 402 ? 'billing_error' : 'invalid_request_error'
    // Never `server_error`: the client would send the question again by itself, and an answer is billed.
    return refuse(type, code || 'refused', words)
  }

  // ---- The list

  #row = (one: Conversation) => one.row(one.archived || this.#archived.has(one.id), this.#many)
  #rows = (): SessionRow[] => [...this.#conversations.values()].filter(({ id }) => !this.#archived.has(id)).map((one) => this.#row(one))

  #push(event: string, session: string | null, payload: object) {
    for (const peer of this.#peers) for (const [sub, about] of peer.subs) if (about === session) peer.send({ event, sub, payload })
  }
  #tellRow = (one: Conversation) => !this.#archived.has(one.id) && this.#push('sessionsChanged', null, { rows: [this.#row(one)], removed: [] })

  #made(id: string): Conversation {
    let one = this.#conversations.get(id)
    if (one) return one
    one = new Conversation(id, this.#at(), (told) => this.#told(id, told))
    this.#conversations.set(id, one)
    return one
  }

  #told(id: string, { events, delta, queue, live }: Told) {
    const one = this.#conversations.get(id)
    if (!one) return
    if (events) this.#push('sessionEvents', id, { session: id, events })
    if (delta) this.#push('sessionDelta', id, { session: id, delta })
    if (queue) this.#push('sessionQueue', id, { session: id, queue: one.queue.map(shown) })
    if (live) this.#push('sessionLive', id, liveOf(one))
    if (live || queue) this.#tellRow(one)
  }

  /** Asks the service what it keeps. Once at a time, and what was known stays when it does not answer. */
  /** When the service last gave the list. */
  #askedAt = 0
  #list(): Promise<void> {
    return (this.#listing ??= this.#ask().then(() => this.#adopt()).finally(() => {
      this.#listing = undefined
      if (this.#many) this.#later('list', LIST_MS, () => this.#hasList() && void this.#list())
    }))
  }
  #hasList = () => [...this.#peers].some(({ subs }) => [...subs.values()].includes(null))

  async #ask() {
    const began = this.#now()
    const { status, body } = await this.#call('GET', LIST)
    if (good(status)) this.#askedAt = this.#now()
    if (this.#over) return
    if (!good(status)) {
      if (status === 404) this.#many = false
      // Not reached: the one that this device knows of shows all the same.
      else this.#later('list', RETRY_MS, () => this.#hasList() && void this.#list())
      const kept = this.#many ? undefined : this.#options.keep.read()
      if (kept && !this.#conversations.has(kept) && !this.#archived.has(kept)) {
        this.#tellRow(this.#made(kept))
        // Its first message names it, and only the service has that.
        await this.#load(this.#made(kept))
      }
      return
    }
    this.#many = true
    const rows = [...list(obj(body).conversations)]
    let next = str(obj(body).next)
    while (next && !this.#listed && rows.length < MOST_LISTED) {
      const page = `&before=${encodeURIComponent(next)}`
      const more = await this.#call('GET', `${LIST}${page}`)
      if (this.#over) return
      // What was read shows. The next look asks for all of them again.
      if (!good(more.status)) break
      rows.push(...list(obj(more.body).conversations))
      next = str(obj(more.body).next)
    }
    this.#listed ||= !next || rows.length >= MOST_LISTED
    const listed = new Set<string>()
    for (const row of rows) {
      const id = str(row.id)
      if (!/^[A-Za-z0-9._-]{1,64}$/.test(id) || Number.isNaN(Date.parse(str(row.updatedAt))) || this.#deleted.has(id) || (this.#archived.has(id) && row.archived !== true)) continue
      this.#archived.delete(id)
      listed.add(id)
      const one = this.#made(id)
      one.archived = row.archived === true
      const moved = one.updatedAt !== str(row.updatedAt)
      one.title = str(row.title).trim() || one.title || 'Untitled conversation'
      if (!one.loaded) one.createdAt = one.updatedAt = one.actedAt = str(row.updatedAt)
      // It went on elsewhere, such as in Slack or on the phone.
      else if (moved && !one.turn && Date.parse(str(row.updatedAt)) > Date.parse(one.updatedAt)) void this.#sync(one)
      one.unread = row.unread === true && !one.archived
      this.#tellRow(one)
    }
    // Not on the pages that were read says nothing. With no next page it was archived or deleted elsewhere.
    if (next) return
    const removed = [...this.#conversations.values()].filter(({ id, turn, updatedAt }) => !listed.has(id) && !turn && !this.#asking.has(id) && Date.parse(updatedAt) < began)
    for (const { id } of removed) this.#conversations.delete(id)
    if (removed.length) this.#push('sessionsChanged', null, { rows: [], removed: removed.map(({ id }) => id) })
  }

  /** The person has it open: its answers are read. */
  #read(one: Conversation) {
    if (!this.#many || !one.unread) return
    one.unread = false
    void this.#call('POST', `/agent/conversations/${encodeURIComponent(one.id)}/read`, { upTo: one.updatedAt })
  }

  // ---- What the service has of one

  async #load(one: Conversation) {
    if (one.loaded || one.turn) return
    await this.#sync(one)
  }

  readonly #syncing = new Map<string, Promise<void>>()
  #sync(one: Conversation): Promise<void> {
    let under = this.#syncing.get(one.id)
    if (!under) this.#syncing.set(one.id, (under = this.#fetch(one).finally(() => this.#syncing.delete(one.id))))
    return under
  }
  async #fetch(one: Conversation) {
    const { status, body } = await this.#call('GET', `/agent/conversations/${encodeURIComponent(one.id)}`)
    // A question went out meanwhile: its own answer says the rest.
    if (this.#over || one.turn) return
    if (status === 404) return this.#forgotten(one)
    if (!good(status)) {
      // It opens all the same, and says why it is empty. The next look asks again.
      if (!one.loaded && one.head === 0) one.add([notice(`${refusalOf({ status, body }).words} Your earlier messages show once it answers.`)], this.#at())
      return
    }
    const turns = turnsIn(body)
    const open = withoutAnswer(body)
    this.#keyed = !!open
    if (one.uncounted) {
      one.uncounted = false
      one.count(turns)
    }
    one.slide(turns)
    // It has fewer than before: it forgot, and somebody began again under the same id.
    if (turns.length < one.known) this.#forgotten(one)
    if (turns.length >= MOST_TURNS && one.head === 0) one.add([notice(LATEST_ONLY)], this.#at())
    // One that showed as not sent has arrived after all: its key says so.
    const { sent } = this.#book.read()
    const has = (key: string) => turns.some((turn) => turn.role === 'user' && turn.key === key)
    this.#has(one.read(turns, this.#now(), sent.filter(({ conversation, key, unsure }) => conversation === one.id && !open?.has(key) && (!unsure || has(key)))))
    one.loaded = true
    const runs = ({ key, unsure }: Sent) => unsure && open?.get(key) === 'running'
    if (sent.some(runs)) void this.#write(one, { sent: (each) => (runs(each) ? { ...each, unsure: undefined, went: this.#now() } : each) }).then(() => this.#take(one))
    this.#watchTime(one)
  }

  // ---- What went out and what waits, for all tabs (book.ts)

  #sentOf = (one: Conversation) => this.#book.read().sent.filter(({ conversation, unsure }) => conversation === one.id && !unsure)

  /** `line`: the messages that wait. `sent`: each question that went out, or undefined to drop it. */
  #write(one: Conversation, { line, sent }: { line?(line: readonly Waiting[]): readonly Waiting[]; sent?(sent: Sent): Sent | undefined }, more: readonly Sent[] = []): Promise<void> {
    if (line) one.setQueue([...line(one.queue)])
    return this.#book.change((pages) => {
      const next = line?.(pages.waiting[one.id] ?? []) ?? pages.waiting[one.id] ?? []
      const { [one.id]: _, ...others } = pages.waiting
      const kept = pages.sent.flatMap((each) => sent?.(each) ?? (sent ? [] : [each])).filter(({ key, went, stopped }) => (stopped || went > this.#now() - KEPT_MS) && !more.some((other) => other.key === key))
      const old = kept.filter(({ stopped }) => stopped).slice(0, -MOST_STOPPED)
      return { sent: [...kept.filter((each) => !old.includes(each)), ...more], waiting: next.length ? { ...others, [one.id]: next } : others }
    })
  }
  /** The service has these with their answers. A stopped one stays: its answer stays out, also after a reload. */
  #has(keys: readonly string[]) {
    if (keys.length) void this.#book.change((pages) => ({ ...pages, sent: pages.sent.filter(({ key, stopped }) => stopped || !keys.includes(key)) }))
  }

  /** The person's questions and messages from before a reload, or from another tab. */
  #adopt() {
    if (this.#over || this.#many === undefined) return
    const { sent, waiting } = this.#book.read()
    const about = new Set([...sent.filter(({ unsure }) => !unsure).map(({ conversation }) => conversation), ...Object.keys(waiting)])
    for (const one of this.#conversations.values()) if (one.queue.length) about.add(one.id)
    for (const id of about) {
      if (this.#archived.has(id)) continue
      const one = this.#made(id)
      void this.#load(one).then(() => this.#take(one))
    }
  }
  /** Conversations whose line was looked at since this app began. */
  readonly #lined = new Set<string>()
  #take(one: Conversation) {
    if (this.#over || this.#archived.has(one.id)) return
    const line = this.#book.read().waiting[one.id] ?? []
    // The first of them is just leaving otherwise.
    if (!this.#asking.has(one.id)) one.setQueue([...line])
    if (!this.#lined.has(one.id)) {
      this.#lined.add(one.id)
      const old = ({ at, held }: Waiting) => !held && (at ?? 0) < this.#now() - FRESH_MS
      if (line.some(old)) void this.#write(one, { line: (line) => line.map((each) => (old(each) ? { ...each, held: true } : each)) })
    }
    for (const sent of this.#sentOf(one).sort((a, b) => a.at - b.at)) {
      if (one.turn?.id === sent.turn && sent.stopped) one.turn.stop.abort()
      // Its own question is on its way, or another one is: this one comes after it.
      if (one.turn || this.#asking.has(one.id)) return
      if (one.told.has(sent.turn)) continue
      if (!sent.stopped && one.knows(sent)) {
        this.#has([sent.key])
        continue
      }
      const stop = new AbortController()
      one.begin(sent.text, sent.turn, stop, new Date(sent.at).toISOString())
      if (sent.stopped) one.end('interrupted', this.#at())
      else if (sent.error) one.end('error', this.#at(), { error: sent.error })
      else return void this.#await(one, sent, UNKNOWN)
    }
    this.#follow(one)
  }

  /**
   * The question of the turn under way is out, and its answer does not come here: the connection broke off, the page was
   * loaded again, or another tab asked. The service goes on by itself and keeps a question only together with its answer,
   * so this looks until both are there. It never asks again. `lost`: what to say when they do not come.
   */
  async #await(one: Conversation, sent: Sent, lost: string) {
    const { turn } = one
    if (!turn) return
    const { signal } = turn.stop
    let error: string | undefined
    while (!this.#over && !signal.aborted) {
      const { status, body } = await this.#call('GET', `/agent/conversations/${encodeURIComponent(one.id)}`, undefined, { signal })
      if (this.#over || signal.aborted) break
      const turns = turnsIn(body)
      if (good(status)) one.slide(turns)
      const since = sent.at - SAME_CLOCK_MS
      const { message } = askOf(sent.text, [])
      // Not told how many it has, or it began again: then only the time says which turns are new.
      const open = good(status) ? withoutAnswer(body) : undefined
      if (good(status)) this.#keyed = !!open
      const state = open?.get(sent.key)
      const place = state ? -1 : findAsked(turns, message, since, sent.key)
      if (good(status) && (one.uncounted || turns.length < one.known)) one.known = Math.max(place, 0)
      // Its key names it, also when it was counted already.
      else if (str(turns[place]?.key)) one.known = Math.min(place, one.known)
      if (good(status) && place >= one.known) {
        one.uncounted = false
        this.#has(one.read(turns, this.#now(), [sent, ...this.#sentOf(one).filter(({ key }) => key !== sent.key)]))
        one.loaded = true
        break
      }
      // The tab that asked was told why there is none.
      error = this.#book.read().sent.find(({ key }) => key === sent.key)?.error
      if (error) break
      if (state === 'unanswered') {
        error = LOST
        break
      }
      // Without an answer to the look itself nothing is known, so the time does not count.
      if (state !== 'running' && (good(status) || status === 404) && this.#now() >= sent.went + (open ? ARRIVES_MS : ANSWERS_MS)) {
        error = lost
        break
      }
      await new Promise((next) => {
        this.#later(`look:${one.id}`, LOOK_MS, () => next(undefined))
        signal.addEventListener('abort', next, { once: true })
      })
    }
    if (this.#over) return
    if (one.turn === turn) one.end(signal.aborted ? 'interrupted' : error ? 'error' : 'completed', this.#at(), error ? { error } : {})
    // What waits was written with this answer in mind: the person says how it goes on.
    if (error) await this.#failed(one, sent.key, error, true)
    this.#read(one)
    this.#watchTime(one)
    this.#take(one)
  }
  #failed = async (one: Conversation, key: string, error: string, holds = false) => {
    await this.#write(one, { sent: (each) => (each.key === key ? { ...each, error, ...(this.#keyed && { again: true }) } : each), ...(holds && { line: (line) => line.map((each) => ({ ...each, held: true })) }) })
    // The person may send it again from any tab.
    if (this.#keyed) (await this.#book.claim(key))?.()
  }

  /** The service has nothing of it any more. What is on screen stays, with a line that says so. */
  #forgotten(one: Conversation) {
    const had = one.known > 0 || one.events.some(({ event }) => event.kind === 'user')
    if (had) one.add([notice(this.#many === false ? GONE_HERE : GONE_KEPT)], this.#at())
    else if (one.head === 0) one.add([notice(this.#many === false ? GONE : EMPTY_KEPT)], this.#at())
    one.known = 0
    one.loaded = true
    for (const [card, { state }] of one.writes) if (state === 'waiting') one.settle(card, 'expired', this.#at())
  }

  /** What time alone changes: a write expires, and the service forgets. */
  #watchTime(one: Conversation) {
    const waiting = [...one.writes.values()].filter(({ state }) => state === 'waiting')
    const next = Math.min(...waiting.map(({ write }) => Date.parse(write.expiresAt ?? '') || Infinity))
    if (next < Infinity) this.#later(`expires:${one.id}`, Math.max(next - this.#now(), 0), () => {
      for (const { write } of waiting) if (one.writes.get(write.card)?.state === 'waiting' && Date.parse(write.expiresAt ?? '') <= this.#now()) one.settle(write.card, 'expired', this.#at())
      this.#watchTime(one)
    })
    if (waiting.length) this.#later(`page:${one.id}`, PAGE_MS, () => {
      if (!this.#isOpen(one)) return
      void (one.turn ? Promise.resolve() : this.#sync(one)).then(() => this.#watchTime(one))
    })
    if (this.#many === false && one.known > 0) this.#later(`forgets:${one.id}`, Math.max(Date.parse(one.updatedAt) + FORGETS_MS - this.#now(), 60_000), () => !one.turn && void this.#sync(one))
  }
  #isOpen = ({ id }: Conversation) => [...this.#peers].some(({ subs }) => [...subs.values()].includes(id))

  #later(name: string, ms: number, run: () => void) {
    clearTimeout(this.#timers.get(name))
    if (this.#over) return
    // A longer wait than a timer can take is as good as never.
    if (ms > 2 ** 31 - 1) return
    const timer = setTimeout(() => (this.#timers.delete(name), run()), ms)
    ;(timer as { unref?(): void }).unref?.()
    this.#timers.set(name, timer)
  }

  // ---- Questions and answers

  async #create(text: string, key: string) {
    await this.#list()
    // The service keeps one: a new session goes on in it.
    const kept = this.#many ? undefined : [...this.#conversations.values()].find(({ id }) => !this.#archived.has(id))
    // The same words went out before, and nobody knows whether they arrived: they go on where they were.
    const before = this.#book.read().sent.find((one) => one.unsure && one.text === text && !this.#conversations.has(one.conversation))
    const one = kept ?? this.#made(before?.conversation ?? `c-${key.replace(/[^A-Za-z0-9]/g, '').slice(0, 48) || Math.random().toString(36).slice(2)}`)
    if (!kept) one.loaded = true
    try {
      const { turn } = await this.#send(one, text, key)
      return { row: this.#row(one), start: {}, turn }
    } catch (error) {
      // Nothing was asked, so there is nothing to keep.
      if (!kept && one.head === 0) {
        this.#conversations.delete(one.id)
        this.#push('sessionsChanged', null, { rows: [], removed: [one.id] })
      }
      throw error
    }
  }

  async #send(one: Conversation, text: string, key: string): Promise<{ turn: string; queued: boolean }> {
    if (one.archived) refuse('invalid_request_error', 'archived', 'This session is archived. Start a new one with Nexus.')
    if (!text.trim()) refuse('invalid_request_error', 'empty_message', 'Write something first.')
    const { wrong } = askOf(text, this.#context?.items ?? [])
    if (wrong) refuse('invalid_request_error', 'message_unclear', wrong)
    if (text.length > MAX_CHARS) refuse('invalid_request_error', 'message_too_long', `A message to Nexus can have up to ${MAX_CHARS.toLocaleString('en-US')} characters. This one has ${text.length.toLocaleString('en-US')}.`)
    const turn = turnOfKey(key || `n${this.#next++}`)
    // It went out before a reload, or from another tab, and may have its answer by now.
    if (one.told.has(turn)) return { turn, queued: false }
    if (this.#book.read().sent.some((sent) => sent.key === key && !sent.unsure)) return (this.#adopt(), { turn, queued: false })
    if (one.queue.some((waits) => waits.key === key)) return { turn, queued: true }
    if (one.turn || this.#asking.has(one.id)) {
      await this.#write(one, { line: (line) => [...line, { turn, text, held: false, key, at: this.#now() }] })
      // The answer before it may have come meanwhile.
      this.#follow(one)
      return { turn, queued: true }
    }
    try {
      await this.#run(one, text, key, turn)
    } catch (error) {
      this.#follow(one)
      throw error
    }
    return { turn, queued: false }
  }

  /** Conversations with a question on its way that the service has not taken yet. */
  readonly #asking = new Map<string, AbortController>()

  #context: { items: ContextItem[]; at: number } | undefined
  /** Reads what an `@` may name. When that fails, the name goes as a word. */
  async #named() {
    if (this.#context && this.#now() - this.#context.at < NAMED_MS) return
    const answer = await Promise.race([this.#call('GET', '/agent/context'), new Promise<undefined>((late) => setTimeout(late, GREET_MS))])
    if (answer && good(answer.status)) this.#context = { items: contextOf(answer.body), at: this.#now() }
  }

  /** Resolves once the service took the question. The answer goes on by itself. Throws when it refused. */
  async #run(one: Conversation, text: string, key: string, turn: string): Promise<void> {
    const stop = new AbortController()
    this.#asking.set(one.id, stop)
    try {
      if (mentions(text)) await this.#named()
      await this.#load(one)
      if (one.known > 0 && this.#now() - Date.parse(one.updatedAt) > STALE_MS) await this.#sync(one)
    } catch {
      // The question itself says what is wrong.
    }
    let begun = false
    const begin = () => {
      if (begun) return
      begun = true
      this.#asking.delete(one.id)
      this.#archived.delete(one.id)
      if (!this.#many) this.#options.keep.write(one.id)
      one.begin(text, turn, stop, this.#at())
    }
    const before = one.known
    const { message, skill, context, wrong } = askOf(text, this.#context?.items ?? [])
    if (wrong) {
      this.#asking.delete(one.id)
      refuse('invalid_request_error', 'message_unclear', wrong)
    }
    // The service may have these words from a try that got no answer.
    const unsure = this.#book.read().sent.find((each) => (each.unsure || each.again) && each.conversation === one.id && each.text === text)
    const now = this.#now()
    const out: Sent = { key: unsure?.key ?? key, conversation: one.id, turn, text, at: unsure?.at ?? now, went: now }
    // One with the same words was answered lately: this may be that one, sent again after this app was closed.
    const twin = !unsure && findAsked(one.asked, message, now - AGAIN_MS, key) >= 0
    const letGo = await this.#book.claim(out.key)
    if (!letGo) {
      // Another tab sends it.
      this.#asking.delete(one.id)
      return this.#adopt()
    }
    // Before it leaves: whatever happens to this page, the question is there, and nobody sends it again.
    await this.#write(one, { line: (line) => line.filter((each) => each.key !== key) }, [out])
    /** It never became a question, or its answer is here. */
    const done = () => this.#write(one, { sent: (each) => (each.key === out.key ? undefined : each) })
    if (this.#over) return
    let repeated = false
    /** The service said that it has it. */
    let heard = false
    let over: { event: string; data: Args } | undefined
    return new Promise<void>((taken, refused) => {
      const late = setTimeout(() => (begin(), taken()), TAKEN_MS)
      const onEvent = (event: string, data: unknown) => {
        if (this.#over || stop.signal.aborted) return
        const said = obj(data)
        if (event === 'error' && said.error === 'repeated') return void (repeated = true)
        heard = true
        if (event === 'started' && twin) return
        begin()
        taken()
        if (event === 'text') one.stream(str(said.delta), this.#at())
        else if (event === 'step') one.step(str(said.line), this.#at())
        else if (event === 'seen') one.saw(said, this.#at())
        else if (event === 'model') {
          one.model = str(said.model) || one.model
          one.thinks(this.#at())
        }
        else if (event === 'done' || event === 'error') over = { event, data: said }
      }
      void this.#call('POST', '/agent/ask', { message, conversation: one.id, stream: true, surface: this.#options.surface ?? 'desktop', ...(this.#options.texts && { texts: true }), ...(skill && { skill }), ...(context && { context }) }, { key: out.key, signal: stop.signal, onEvent }).then((answer) => {
        clearTimeout(late)
        if (this.#over) return
        // The service answers some questions as plain JSON, though a stream was asked for.
        if (!over && good(answer.status) && answer.body) over = { event: 'done', data: obj(answer.body) }
        // Stopped before the service said a word.
        if (stop.signal.aborted) begin()
        else if (repeated || (answer.status === 409 && refusalOf(answer).code === 'repeated')) {
          if (twin && !begun) {
            // Question and answer are in the session already.
            this.#asking.delete(one.id)
            taken()
            return void done().then(() => this.#take(one))
          }
          begin()
          taken()
          // An earlier run of this app may have sent it, so its answer can be older than this try.
          return void this.#await(one, { ...out, at: unsure ? out.at : now - AGAIN_MS }, LOST)
        }
        if (!begun && !over) {
          this.#asking.delete(one.id)
          const known = !unclear(answer)
          return void this.#write(one, { sent: (each) => (each.key !== out.key ? each : known ? undefined : { ...each, unsure: true }) }).then(() => {
            // The person may send it again from any tab.
            letGo()
            // Whether it arrived can be asked: then it shows as sent after all.
            if (!known && this.#keyed) this.#later(`look:${one.id}`, LOOK_MS, () => !one.turn && this.#conversations.has(one.id) && void this.#sync(one))
            try {
              this.#refused(answer)
            } catch (error) {
              refused(error as Error)
            }
          })
        }
        begin()
        taken()
        // It broke off on the way, and the service goes on.
        if (!over && !stop.signal.aborted && (unclear(answer) || good(answer.status))) return void this.#await(one, out, heard ? LOST : UNKNOWN)
        this.#finish(one, out, over, answer, before)
      })
    })
  }

  #finish(one: Conversation, { key, turn, text }: Sent, over: { event: string; data: Args } | undefined, answer: AgentAnswer, before: number) {
    const at = this.#at()
    if (one.turn?.stop.signal.aborted) {
      one.end('interrupted', at)
      void this.#write(one, { sent: (each) => (each.key === key ? { ...each, stopped: true } : each) })
    }
    else if (over?.event === 'done') {
      const messages = list(over.data.messages)
      const remembers = num(obj(messages.find(({ kind }) => kind === 'answer')?.conversation).answers)
      // The service started again between the two: what came before is not in this answer.
      if (before > 0 && remembers === 1) one.add([notice("Nexus no longer had the messages before this one, so the answer doesn't use them.")], at, turn)
      const said = saidOf(messages, turn)
      one.take(said, at, turn)
      one.end('completed', at, { costUsd: said.costUsd })
      // Questions that failed before it are behind the person now. A stopped one with the same words could pass for this one.
      void this.#write(one, { sent: (each) => (each.key === key || (each.conversation === one.id && (each.error || each.text === text)) ? undefined : each) })
    } else {
      const { words } = refusalOf(over ? { status: num(over.data.status) ?? 502, body: over.data } : answer)
      one.end('error', at, { error: words })
      void this.#failed(one, key, words)
    }
    this.#read(one)
    // Until it is counted, a look must not take this turn for a new one.
    one.uncounted = true
    // The service keeps the question, and an answer when there was one.
    void this.#count(one).then(() => this.#watchTime(one))
    this.#take(one)
  }

  /** How many turns the service now has, so that the next look adds only what is new. */
  async #count(one: Conversation) {
    const { status, body } = await this.#call('GET', `/agent/conversations/${encodeURIComponent(one.id)}`)
    if (this.#over) return
    // Not told, or the next question is out: the next look only counts, or it would show these words a second time.
    one.uncounted = !good(status) || !!one.turn
    if (good(status)) this.#keyed = !!withoutAnswer(body)
    if (!one.uncounted) one.count(turnsIn(body))
    one.loaded = true
  }

  /** The next message that waits goes out. */
  #follow(one: Conversation) {
    const [next, ...rest] = one.queue
    if (!next || next.held || one.turn || this.#asking.has(one.id)) return
    one.setQueue(rest)
    this.#run(one, next.text, next.key, next.turn).catch((error: Error) => {
      // It stays, and says why. The person sends it again or takes it back.
      const why = error instanceof Refused ? error.error : undefined
      void this.#write(one, { line: (line) => [{ ...next, held: true, error: why ?? { type: 'server_error', code: 'internal', message: error.message } }, ...line] })
    })
  }

  async #queued(one: Conversation, turn: string, change: Args) {
    const found = one.queue.find((message) => message.turn === turn)
    if (!found) return refuse('not_found', 'message_not_queued', 'This message is no longer in the queue.')
    const put = (more: Partial<Waiting>) => (line: readonly Waiting[]) => line.map((each) => (each.turn === turn ? { ...each, ...more } : each))
    const rest = (line: readonly Waiting[]) => line.filter((each) => each.turn !== turn)
    const { kind } = change
    if (kind === 'sendNow' && one.turn) refuse('invalid_request_error', 'turn_running', 'Nexus takes one message at a time. It goes after this answer.')
    // A new key: the one before may have been refused.
    const again = { ...found, held: false, error: undefined, key: `${found.key}-${this.#next++}`, at: this.#now() }
    const line =
      kind === 'cancel' ? rest
      : kind === 'edit' ? put({ text: str(change.text), error: undefined })
      : kind === 'hold' ? put({ held: change.held === true, error: undefined })
      : kind === 'move' ? (line: readonly Waiting[]) => rest(line).toSpliced(num(change.position) ?? 0, 0, ...line.filter((each) => each.turn === turn))
      : kind === 'sendNow' ? (line: readonly Waiting[]) => [again, ...rest(line)]
      : refuse('invalid_request_error', 'not_supported', "A waiting message can't do this.")
    await this.#write(one, { line })
    this.#follow(one)
    return {}
  }

  // ---- What waits for a yes

  /**
   * Nothing here says yes by itself. A yes goes out only for a write that asks first, can be undone and is offered in
   * the chat: all others are allowed on their page in the browser alone.
   */
  async #decide(one: Conversation, card: string, decision: string, message: string) {
    const found = one.writes.get(card)
    if (found?.state !== 'waiting') return refuse('invalid_request_error', 'prompt_not_open', 'This request is no longer open.')
    const { write } = found
    if (decision === 'edit') return this.#edit(one, card, message)
    const yes = decision === 'allow' || decision === 'allowAlways'
    if (!yes && decision !== 'deny') return refuse('invalid_request_error', 'decision_unknown', "Nexus doesn't recognize this answer.")
    if (yes && !write.mayApprove) return refuse('permission_error', 'confirm_in_nexus', 'Nexus always asks for this one in the browser.')
    if (!yes && !write.mayDecline) return refuse('permission_error', 'confirm_in_nexus', 'Answer this one in the browser.')
    if (decision === 'allowAlways' && !write.mayAlways) return refuse('permission_error', 'always_not_offered', 'Nexus always asks before this kind of change.')
    if (write.expiresAt && Date.parse(write.expiresAt) <= this.#now()) {
      one.settle(card, 'expired', this.#at())
      return refuse('invalid_request_error', 'expired', EXPIRED)
    }
    const { status, body } = await this.#call('POST', `/agent/writes/${card}/${yes ? 'approve' : 'decline'}`, decision === 'allowAlways' ? { always: true } : {})
    const said = obj(body)
    const outcome = str(said.outcome)
    if (good(status) && said.card === card && ['written', 'held', 'failed', 'declined', 'running'].includes(outcome)) {
      const result = obj(said.result)
      one.settle(card, outcome as WriteState, this.#at(), { text: str(said.text), url: safeUrl(result.url), hold: holdOf(said.hold), always: said.always === true, consent: consentOf(said.consent) })
      this.#watchTime(one)
      return {}
    }
    return this.#undecided(one, card, { status, body })
  }

  #undecided(one: Conversation, card: string, answer: AgentAnswer): never {
    const { status } = answer
    const { code, words } = refusalOf(answer)
    if (status === 410 || code === 'expired') {
      one.settle(card, 'expired', this.#at())
      return refuse('invalid_request_error', 'expired', EXPIRED)
    }
    if (status === 404 || code === 'already_decided') {
      // Whether it was a yes is not said, so nothing here claims it.
      one.settle(card, 'replaced', this.#at(), { text: 'Already answered somewhere else, or no longer open.' })
      return refuse('invalid_request_error', 'prompt_not_open', 'This request is no longer open.')
    }
    if (code === 'person_credential_required') return refuse('permission_error', code, 'Only you can answer this, with your own sign-in.')
    // No answer: the yes may have arrived. Asked again, the service says so.
    return refuse('invalid_request_error', code || 'refused', good(status) || status === 0 ? 'No reply from Nexus. It may already have your answer. Try again to check.' : words)
  }

  async #edit(one: Conversation, card: string, message: string) {
    const { write } = one.writes.get(card)!
    let changes: Args = {}
    try {
      changes = obj(JSON.parse(message))
    } catch {
      // Then nothing changed.
    }
    const names = Object.keys(changes)
    if (names.length === 0 || names.some((name) => !write.edit.some((field) => field.name === name))) return refuse('invalid_request_error', 'not_editable', 'Change a field first, or answer it as it is.')
    const answer = await this.#call('PATCH', `/agent/writes/${card}`, { arguments: changes })
    const next = good(answer.status) && obj(answer.body).replaces === card ? writeOf(obj(answer.body).action) : undefined
    if (!next || next.card === card) return this.#undecided(one, card, answer)
    const at = this.#at()
    one.settle(card, 'replaced', at, { text: 'You changed it.' })
    one.take(saidOf([obj(answer.body).action], card), at)
    this.#watchTime(one)
    return {}
  }

  // ---- The rest

  async #update(one: Conversation, args: Args) {
    if (typeof args.title === 'string') refuse('invalid_request_error', 'not_supported', 'Nexus names its conversations itself.')
    if (args.archived === true && !one.archived) await this.#archive(one)
    if (args.archived === false) {
      if (this.#many) refuse('invalid_request_error', 'not_supported', "Nexus can't bring an archived conversation back.")
      this.#archived.delete(one.id)
      this.#options.keep.write(one.id)
      this.#tellRow(one)
    }
    return { row: this.#row(one) }
  }

  async #archive(one: Conversation) {
    if (this.#many) {
      const answer = await this.#call('POST', `/agent/conversations/${encodeURIComponent(one.id)}/archive`, {})
      if (!good(answer.status) && answer.status !== 404) this.#refused(answer)
    } else this.#options.keep.write(undefined)
    this.#leave(one)
    // The service lists it as archived from now on, under an id of its own.
    if (this.#many) void this.#list()
  }

  /** For good, with every message. Nothing goes here before the service says that it is gone there. */
  async #delete(one: Conversation) {
    const stays = (words: string) => refuse('invalid_request_error', 'not_deleted', words)
    // It keeps none, and forgets this one by itself. Whether it kept a copy before, nobody can say.
    if (!this.#many) stays("Nexus can't delete sessions yet. Nothing was deleted.")
    const answer = await this.#call('DELETE', `/agent/conversations/${encodeURIComponent(one.id)}`)
    const { status, body } = answer
    if (!good(status) || obj(body).deleted !== true) {
      if (status === 404) stays("Nexus didn't find this session, so nothing was deleted.")
      if (status === 405 || refusalOf(answer).code === 'conversations_delete_off') stays("Nexus can't delete sessions yet. Nothing was deleted.")
      if (status === 0 || status >= 500 || good(status)) stays("Nexus didn't confirm that it was deleted, so it stays here. Try again in a moment.")
      this.#refused(answer)
    }
    this.#deleted.add(one.id)
    this.#leave(one)
    this.#conversations.delete(one.id)
  }

  #leave(one: Conversation) {
    this.#archived.add(one.id)
    one.turn?.stop.abort()
    void this.#write(one, { line: () => [], sent: (each) => (each.conversation === one.id ? undefined : each) })
    this.#push('sessionsChanged', null, { rows: [], removed: [one.id] })
  }
}

/** Where `text` was asked last, at `since` or later, among the turns that the service has. -1: not there. */
const findAsked = (turns: readonly Args[], text: string, since: number, key: string) => turns.findLastIndex((turn) => isAsked(turn, { key, words: text.trim(), since }))
/** The questions that arrived and have no answer, by their key. Undefined: the service cannot say, which is no "did not arrive". */
const withoutAnswer = (body: unknown) => {
  const { unanswered } = obj(body)
  return Array.isArray(unanswered) ? new Map(unanswered.map(obj).map((one) => [str(one.key), one.state === 'running' ? 'running' : 'unanswered'] as const)) : undefined
}

/** Nobody knows whether the service got it. A code of its own says that it did not take it. */
const unclear = (answer: AgentAnswer) => answer.status === 0 || (answer.status >= 500 && !NOT_TAKEN.has(refusalOf(answer).code))
const NOT_TAKEN = new Set(['busy', 'memory_unavailable', 'agents_api_unconfigured', 'agents_api_refused_token'])
/** Out, and neither stopped nor failed. */
const isOut = (one: Sent) => !one.unsure && !one.stopped && !one.error

const UNKNOWN = 'The connection broke off, so it is not known whether Nexus got this message. Send it again if you still need an answer.'
const LOST = 'Nexus got this message, but its answer was lost. Send it again to get a new one.'
const EXPIRED = 'This expired, so nothing was done. Ask Nexus again.'
const good = (status: number) => status >= 200 && status < 300
const shown = ({ turn, text, held, error }: Waiting) => ({ turn, text, held, ...(error && { error }) })
const turnOf = ({ turn }: Conversation) => (turn ? { id: turn.id, state: 'running', startedAt: turn.startedAt } : null)
const liveOf = (one: Conversation) => ({
  session: one.id, head: one.head, partials: one.streamed ? [{ id: one.streamed.id, text: one.streamed.text, offset: 0, kind: 'text' }] : [], prompts: one.prompts(), turn: turnOf(one), queue: one.queue.map(shown),
})

/** What the service said the last time it was asked for a conversation. */
const turnsIn = (body: unknown) => list(obj(body).displayTurns ?? obj(body).turns)
