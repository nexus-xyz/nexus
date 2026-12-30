import { type ErrorObject, OPERATIONS, type Project, PROTOCOL_VERSION, type StoredEvent } from '../nexus-kit/protocol/types'
import type { Rest } from '../rest/api'
import { bool, list, num, obj, type Obj, query, seg, str } from '../rest/read'
import type { Served } from '../served'
import { eventsOfChat } from './chat'
import { fromRoom, roomSessions } from '../channelSessions'
import { chatOf, type Held, sessionOf } from './rows'
import { READ_ONLY, READ_ONLY_WORDS } from './words'

// The core protocol on one side and Gateway's REST calls on the other, for a Gateway that does not offer its own socket
// (yet): the person's cloud sessions are listed and can be read, and deleted where Gateway says so (`canDelete`). Every
// other change is refused with `cloud_read_only`, and makes no call. It knows no Node, Electron or page.
//
// The numbers of a chat's events and of the notices are made up here. So a page starts its open sessions over when it
// changes between this and the socket (models/sessions/live.ts, `startOver`).

interface Peer {
  send(frame: object): void
  close(code: number): void
  /** By subscription: a session's id, or null for the list. */
  subs: Map<number, string | null>
}
interface Watched {
  /** The last event that was sent. */
  head: number
  timer?: ReturnType<typeof setTimeout>
  /** Its time came while nobody looked. */
  due?: boolean
}

class Refused extends Error {
  constructor(readonly error: ErrorObject) {
    super(error.message)
  }
}
const refuse = (type: ErrorObject['type'], code: string, message: string): never => {
  throw new Refused({ type, code, message })
}

/** Rows of one call. Gateway makes up to 200, and looks at each one's machine. */
const PAGE = 100
/** Far more than anybody has. */
const MOST_PAGES = 100
/** The newest rows are asked for again after this, while somebody looks at the list: sooner while one is at work. */
const AGAIN_MS = 60_000
const AGAIN_BUSY_MS = 30_000
/** Every row, as an old one can change too. */
const WHOLE_MS = 5 * 60_000
const EVENTS = 100
/** A session at work is asked for new events after this, and another one after longer. */
const BUSY_MS = 15_000
const QUIET_MS = 60_000
/** A window says once a minute that somebody looks, and says at once when it is hidden (`looked`). After so long without a
 *  word nobody does either. Nothing is asked for until somebody looks. */
const AWAY_MS = 5 * 60_000
/** Gateway asked for fewer calls, or fails: each time twice the wait, up to this. */
const LONGEST_MS = 10 * 60_000
/** How far back it looks for the turn that an event is in, in pages. */
const TURN_PAGES = 5
const OPERATION = new Set<string>(OPERATIONS.map(({ name }) => name))

const NOT_KEPT = 'The messages of this session are only on its machine.'
const GONE = 'The messages of this session were deleted with its machine.'

/** Gateway answered, and what it said will not change by asking again. */
const final = (error: unknown) => {
  const { status = 0 } = error as { status?: number }
  return status >= 400 && status < 500 && status !== 408 && status !== 429
}

export class CloudReads implements Served {
  readonly #peers = new Set<Peer>()
  #rows = new Map<string, Held>()
  #rooms = new Set<string>()
  readonly #watched = new Map<string, Watched>()
  #lookedAt = Date.now()
  /** Calls in a row that Gateway did not want or could not answer. */
  #refusals = 0
  /** The turn that runs after an event, by session and `seq`. Null: none. */
  readonly #turns = new Map<string, string | null>()
  readonly #chats = new Map<string, { updatedAt: string; events: StoredEvent[] }>()
  /** Deleted here. A list that was asked for before can still have them. */
  readonly #deleted = new Set<string>()
  #loaded = false
  /** Gateway was not reached: the app then waits as for any server that is away. */
  #down = false
  #reading: Promise<void> | undefined
  #whole = 0
  #timer: ReturnType<typeof setTimeout> | undefined
  /** The list's time came while nobody looked. */
  #due = false
  #next = 1
  #over = false

  /** `org`: whose sessions these are. */
  constructor(
    private readonly rest: () => Pick<Rest, 'get' | 'delete'>,
    private readonly org?: { id: string; name: string; handle?: string },
    private readonly version = 'rest',
  ) {}

  connect(send: (frame: string) => void, close: (code: number) => void) {
    const peer: Peer = { send: (frame) => this.#peers.has(peer) && send(JSON.stringify(frame)), close, subs: new Map() }
    this.#peers.add(peer)
    return {
      receive: (text: string) => void this.#receive(peer, text),
      end: () => {
        this.#peers.delete(peer)
        this.#rest()
      },
    }
  }

  /** Another person, or the socket is there now. */
  end() {
    this.#over = true
    clearTimeout(this.#timer)
    for (const { timer } of this.#watched.values()) clearTimeout(timer)
    this.#watched.clear()
    this.#peers.clear()
  }

  /** Somebody looks at a window, or it was hidden. What came due meanwhile is read with the next look, and nothing else:
   *  going back and forth between windows asks for no more. Another window that is on screen says so within a minute. */
  looked(looks = true) {
    this.#lookedAt = looks ? Date.now() : -Infinity
    if (!looks || this.#over) return
    if (this.#due && this.#looks(null)) void this.#read()
    for (const [session, watched] of this.#watched) if (watched.due) void this.#more(session, watched)
  }
  #away = () => Date.now() - this.#lookedAt >= AWAY_MS
  /** Not all apps at the same moment, and later after each refusal. */
  #wait = (ms: number) => Math.min(ms * 2 ** Math.min(this.#refusals, 12), Math.max(ms, LONGEST_MS)) * (1 + Math.random() / 5)

  async #receive(peer: Peer, text: string) {
    let frame: Obj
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
      if (this.#down) await this.#read()
      if (this.#down) return peer.close(1011)
      return peer.send({
        hello: {
          protocol: PROTOCOL_VERSION, server: { kind: 'gateway', version: this.version, connection: `rd_${this.#next++}` }, features: ['sessions'],
          limits: { frameBytes: 16_777_216, pingIntervalMs: 60_000, quietTimeoutMs: 150_000, reconnectBaseMs: 500, reconnectMaxMs: 30_000 }, now: new Date().toISOString(),
        },
      })
    }
    const { id, call, args } = frame
    if (typeof id !== 'number' || typeof call !== 'string') return
    try {
      const after: (() => void)[] = []
      const ok = await this.#answer(peer, call, obj(args), after)
      peer.send({ id, ok })
      after.forEach((run) => run())
    } catch (error) {
      if (error instanceof Refused) return peer.send({ id, error: error.error })
      const { status = 0, message } = error as { status?: number; message?: string }
      // The client asks again by itself after `server_error`: every call here only reads, or deletes what may be gone.
      peer.send({ id, error: { type: final(error) ? (status === 404 ? 'not_found' : 'permission_error') : 'server_error', code: status === 404 ? 'session_not_found' : 'unavailable', message: message || "Nexus didn't answer." } })
    }
  }

  /** `after`: what goes out once the answer has. */
  async #answer(peer: Peer, call: string, args: Obj, after: (() => void)[]): Promise<object> {
    const session = str(args.session)
    switch (call) {
      case 'ping':
        return { now: new Date().toISOString() }
      case 'unwatch':
        peer.subs.delete(num(args.sub) ?? -1)
        this.#rest()
        return {}
      case 'watchSessions': {
        const sub = this.#next++
        peer.subs.set(sub, null)
        // A list that is still being read goes to everybody when it is here.
        after.push(() => {
          if (this.#loaded) peer.send(this.#wholeList(sub))
          void this.#read()
        })
        return { sub }
      }
      case 'listSessions': {
        await this.#read()
        return { rows: this.#shown(args), next: null }
      }
      case 'getSession': {
        const { row } = await this.#held(session)
        return { row, prompts: [], turn: null }
      }
      case 'listSessionEvents':
        return this.#events(await this.#held(session), num(args.after) ?? 0, Math.min(num(args.limit) ?? EVENTS, EVENTS))
      case 'watchSession': {
        const held = await this.#held(session)
        const from = num(args.after) ?? 0
        const { events, head } = await this.#events(held, from, EVENTS)
        if (from > head) refuse('invalid_request_error', 'seq_ahead', "`after` is past the session's last event.")
        const sub = this.#next++
        peer.subs.set(sub, session)
        after.push(() => void this.#send(peer, sub, held, events, head))
        return { sub, head }
      }
      case 'deleteSession':
        return this.#delete(session, bool(args.discardUncommitted), after)
      case 'listProjects':
        return { projects: await this.#projects() }
      case 'watchAccount': {
        const sub = this.#next++
        const orgs = this.org ? [this.org] : []
        after.push(() => void this.#projects().then((projects) => peer.send({ event: 'accountChanged', sub, payload: { reset: true, more: false, orgs, projects, removedOrgs: [], removedProjects: [] } })))
        return { sub }
      }
      default:
        return OPERATION.has(call) ? refuse('permission_error', READ_ONLY, READ_ONLY_WORDS) : refuse('invalid_request_error', 'unknown_operation', READ_ONLY_WORDS)
    }
  }

  async #delete(session: string, discardUncommitted: boolean, after: (() => void)[]): Promise<object> {
    // Without a call where the list says no: a Gateway from before this has nothing to ask.
    const known = this.#rows.get(session)?.row as { canDelete?: boolean } | undefined
    if (!known?.canDelete) return refuse('permission_error', READ_ONLY, READ_ONLY_WORDS)
    await this.rest().delete(`/v1/sessions/${seg(session)}${query({ discardUncommitted: discardUncommitted || undefined })}`).catch((error: { status?: number; code?: string; message?: string }) => {
      // An earlier try whose answer was lost did it.
      if (error.status === 404) return
      if (error.status === 409 && error.code === 'confirmation_required') refuse('invalid_request_error', error.code, error.message ?? '')
      throw error
    })
    this.#deleted.add(session)
    this.#rows.delete(session)
    after.push(() => this.#tell((sub) => ({ event: 'sessionsChanged', sub, payload: { rows: [], removed: [session] } })))
    return {}
  }

  // ---- The list

  #shown = ({ archived, project, state }: Obj = {}) => [...this.#rows.values()].map(({ row }) => row).filter((row) => (typeof archived !== 'boolean' || row.archived === archived) && (!str(project) || row.project === project) && (!Array.isArray(state) || !state.length || state.includes(row.state)))
  #wholeList = (sub: number) => ({ event: 'sessionsChanged', sub, payload: { reset: true, more: false, rows: this.#shown(), removed: [] } })
  #tell(event: (sub: number) => object) {
    for (const peer of this.#peers) for (const [sub, about] of peer.subs) if (about === null) peer.send(event(sub))
  }
  #looks = (about: string | null) => [...this.#peers].some(({ subs }) => [...subs.values()].includes(about))

  /** Nobody looks any more: nothing is asked for. */
  #rest() {
    if (!this.#looks(null)) clearTimeout(this.#timer)
    for (const [session, { timer }] of this.#watched) {
      if (this.#looks(session)) continue
      clearTimeout(timer)
      this.#watched.delete(session)
    }
  }

  /** Reads the list. One at a time: whoever asks meanwhile gets the same one. */
  #read(): Promise<void> {
    this.#due = false
    return (this.#reading ??= this.#ask().finally(() => {
      this.#reading = undefined
      clearTimeout(this.#timer)
      if (!this.#over && this.#looks(null)) this.#timer = setTimeout(() => (this.#away() ? (this.#due = true) : void this.#read()), this.#wait([...this.#rows.values()].some(({ row }) => row.busy) ? AGAIN_BUSY_MS : AGAIN_MS))
    }))
  }

  async #ask() {
    const whole = !this.#loaded || Date.now() - this.#whole >= WHOLE_MS
    const found = new Map<string, Held>()
    // Archived chats change seldom: only the whole look reads them. One kind that does not answer leaves the other as it is.
    const sessions = (cursor?: string) => this.rest().get(`/v1/sessions${query({ limit: PAGE, cursor })}`)
    const chats = (archived: string) => (cursor?: string) => this.rest().get(`/v1/chat/sessions${query({ archived, limit: 50, cursor })}`)
    const parts = await Promise.all([this.#pages(sessions, sessionOf, whole, found), ...(whole ? ['exclude', 'only'] : ['exclude']).map((archived) => this.#pages(chats(archived), chatOf, whole, found))])
    if (this.#over) return
    this.#down = parts.includes('unreached')
    if (this.#down) return [...this.#peers].forEach((peer) => peer.close(1011))
    const all = parts.every((part) => part === 'read')
    this.#refusals = all ? 0 : this.#refusals + 1
    // Better some of them than none, and the rest with the next look.
    if (!this.#loaded && !parts.includes('read')) return
    const next = whole && all ? found : new Map([...this.#rows, ...found])
    this.#rooms = roomSessions([...next.values()].map(({ row, root, startedBy }) => ({ id: row.id, parent: row.parent, root, startedBy })), this.#rooms)
    for (const id of this.#rooms) next.delete(id)
    const changed = [...next].filter(([id, { row }]) => JSON.stringify(this.#rows.get(id)?.row) !== JSON.stringify(row)).map(([, { row }]) => row)
    const removed = [...this.#rows.keys()].filter((id) => !next.has(id))
    this.#rows = next
    if (whole && all) this.#whole = Date.now()
    if (!this.#loaded) {
      this.#loaded = true
      this.#tell(this.#wholeList)
    } else if (changed.length || removed.length) this.#tell((sub) => ({ event: 'sessionsChanged', sub, payload: { rows: changed, removed } }))
  }

  /** Whether it was read to its end. A Gateway without this kind has none of it. */
  async #pages(ask: (cursor?: string) => Promise<unknown>, read: (one: Obj, org?: string) => Held | undefined, whole: boolean, into: Map<string, Held>): Promise<'read' | 'partly' | 'unreached'> {
    let cursor: string | undefined
    try {
      for (let page = 0; page < (whole ? MOST_PAGES : 1); page++) {
        const answer: Obj = obj(await ask(cursor))
        for (const one of list(answer.sessions)) {
          const held = read(one, this.org?.id)
          if (held && !this.#deleted.has(held.row.id)) into.set(held.row.id, held)
        }
        cursor = str(answer.nextCursor) || undefined
        if (!cursor) break
      }
      return 'read'
    } catch (error) {
      if ((error as { status?: number }).status === 0) return 'unreached'
      return final(error) && !cursor ? 'read' : 'partly'
    }
  }

  async #held(session: string): Promise<Held> {
    const missing = () => refuse('not_found', 'session_not_found', 'This session is not here.')
    if (this.#rooms.has(session)) return missing()
    const known = this.#rows.get(session)
    if (known) return known
    // Opened by its link before the list is here. A chat says so by its id.
    const read = async (path: string, of: typeof sessionOf) => of(obj(await this.rest().get(`${path}/${seg(session)}`)), this.org?.id)
    const found = await read('/v1/sessions', sessionOf).catch((error: { status?: number }) => {
      if (error.status !== 404 && error.status !== 400) throw error
      return read('/v1/chat/sessions', chatOf)
    })
    if (!found || fromRoom({ id: session, startedBy: found.startedBy })) return missing()
    // A direct link can arrive before the list. Verify its ancestry before serving events.
    const seen = new Set([session])
    for (let ancestor = found.root && found.root !== session ? found.root : found.row.parent; ancestor;) {
      if (seen.has(ancestor) || this.#rooms.has(ancestor) || seen.size > 32) return missing()
      seen.add(ancestor)
      const parent = this.#rows.get(ancestor) ?? sessionOf(obj(await this.rest().get(`/v1/sessions/${seg(ancestor)}`)), this.org?.id)
      if (!parent || fromRoom({ id: ancestor, startedBy: parent.startedBy })) return missing()
      ancestor = parent.row.parent
    }
    return found
  }

  async #projects(): Promise<Project[]> {
    const answer = await this.rest().get<unknown>('/v1/projects').catch((error: unknown) => {
      if (final(error)) return {}
      throw error
    }).catch(() => ({}))
    return list(answer, 'data').flatMap((one) => (one.archivedAt || !str(one.id) ? [] : [{ id: str(one.id), name: str(one.name), org: this.org?.id ?? null }]))
  }

  // ---- One session

  async #events({ row, source }: Held, after: number, limit: number): Promise<{ events: StoredEvent[]; head: number }> {
    if (source === 'chat') {
      const events = await this.#chat(row.id, row.updatedAt)
      return { events: events.slice(after, after + limit), head: events.length }
    }
    const says = (text: string) => ({ events: after > 0 ? [] : [{ seq: 1, at: row.updatedAt, turn: null, event: { kind: 'notice', text } } as StoredEvent], head: 1 })
    // It has not started yet, or its machine is gone and the messages with it.
    if (!source) return row.state === 'starting' ? { events: [], head: 0 } : says(GONE)
    const page = await this.#page(source, { after, limit }).catch((error: { status?: number }) => {
      if (error.status === 404) return undefined
      throw error
    })
    if (!page) return says(GONE)
    if (!bool(page.enabled) || num(page.lastSeq) === undefined) return row.state === 'starting' || row.busy ? { events: [], head: 0 } : says(NOT_KEPT)
    const read = list(page.events)
    // The start of a long history can be gone. The page counts every event, so each one missing has a place.
    const first = Math.min(num(page.firstSeq) ?? 1, num(read[0]?.seq) ?? Infinity)
    if (after + 1 < first) {
      const missing = Array.from({ length: Math.min(limit, first - after - 1) }, (_, n) => ({ seq: after + 1 + n, at: row.createdAt, turn: null, event: { kind: 'omitted', bytes: 0, reason: 'The event is no longer kept.' } }) as StoredEvent)
      return { events: missing, head: num(page.lastSeq)! }
    }
    let turn = read.length ? await this.#turnAfter(row.id, source, after) : null
    const events = read.map((one) => {
      const event = bodyOf(one)
      const id = typeof event.turnId === 'string' ? event.turnId : undefined
      if (event.kind === 'turnStart') turn = id ?? null
      const stored = { seq: num(one.seq) ?? 0, at: new Date(num(one.at) ?? 0).toISOString(), turn: (event.kind === 'turnEnd' && id) || turn, event } as StoredEvent
      if (event.kind === 'turnEnd') turn = null
      return stored
    })
    if (events.length) this.#turns.set(`${row.id}:${events.at(-1)!.seq}`, turn)
    return { events, head: num(page.lastSeq)! }
  }

  #page = async ({ machine, thread }: { machine: string; thread: string }, at: Record<string, number>) => obj(await this.rest().get(`/v1/cloud/machines/${seg(machine)}/history/${seg(thread)}/events${query(at)}`))

  /** The turn that runs once `seq` is over: from what was read already, or from the last start or end before it. */
  async #turnAfter(session: string, source: { machine: string; thread: string }, seq: number): Promise<string | null> {
    if (seq === 0) return null
    const known = this.#turns.get(`${session}:${seq}`)
    if (known !== undefined) return known
    let before = seq + 1
    for (let n = 0; n < TURN_PAGES && before > 1; n++) {
      const events = list((await this.#page(source, { before, limit: EVENTS })).events)
      const mark = events.map(bodyOf).findLast(({ kind }) => kind === 'turnStart' || kind === 'turnEnd')
      if (mark) return mark.kind === 'turnStart' ? str(mark.turnId) || null : null
      const first = num(events[0]?.seq)
      if (!first || first >= before) break
      before = first
    }
    return null
  }

  async #chat(session: string, updatedAt: string): Promise<StoredEvent[]> {
    const known = this.#chats.get(session)
    if (known?.updatedAt === updatedAt) return known.events
    const events = eventsOfChat(list(obj(await this.rest().get(`/v1/chat/sessions/${seg(session)}`)).messages))
    this.#chats.set(session, { updatedAt, events })
    return events
  }

  /** The events after what the page has, to the last one, and then what is new. */
  async #send(peer: Peer, sub: number, held: Held, events: StoredEvent[], head: number) {
    const session = held.row.id
    try {
      while (events.length && peer.subs.has(sub)) {
        peer.send({ event: 'sessionEvents', sub, payload: { session, events } })
        const at = events.at(-1)!.seq
        if (at >= head) break
        ;({ events, head } = await this.#events(held, at, EVENTS))
      }
    } catch {
      // The page watches again from the last one that it has.
      return peer.close(1011)
    }
    if (!peer.subs.has(sub)) return
    peer.send({ event: 'sessionLive', sub, payload: this.#live(session, head) })
    const watched = this.#watched.get(session)
    if (watched) watched.head = Math.min(watched.head, head)
    else {
      this.#watched.set(session, { head })
      this.#later(session)
    }
  }
  #live = (session: string, head: number) => ({ session, head, partials: [], prompts: [], turn: null })

  #later(session: string) {
    const watched = this.#watched.get(session)
    if (watched && !this.#over) watched.timer = setTimeout(() => (this.#away() ? (watched.due = true) : void this.#more(session, watched)), this.#wait(this.#rows.get(session)?.row.busy ? BUSY_MS : QUIET_MS))
  }
  async #more(session: string, watched: Watched) {
    watched.due = false
    try {
      const held = await this.#held(session)
      for (;;) {
        const { events, head } = await this.#events(held, watched.head, EVENTS)
        if (this.#watched.get(session) !== watched || !events.length) break
        // A page that has some of them already leaves those out.
        for (const peer of this.#peers) for (const [sub, about] of peer.subs) if (about === session) peer.send({ event: 'sessionEvents', sub, payload: { session, events } })
        watched.head = events.at(-1)!.seq
        if (watched.head >= head) break
      }
    } catch {
      // The next look brings them.
      this.#refusals++
    }
    if (this.#watched.get(session) === watched) this.#later(session)
  }
}

function bodyOf(one: Obj): Obj {
  if (typeof one.body !== 'string') return { kind: 'omitted', bytes: num(one.omittedBytes) ?? 0, reason: 'The event is larger than the server keeps.' }
  try {
    const event = obj(JSON.parse(one.body))
    if (typeof event.kind === 'string') return event
  } catch {
    // Said below.
  }
  return { kind: 'omitted', bytes: one.body.length, reason: 'The event cannot be read.' }
}
