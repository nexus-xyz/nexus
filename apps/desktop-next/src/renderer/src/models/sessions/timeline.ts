import type { StoredEvent } from '@shared/nexus-kit/protocol/types'
import { eventNote } from '@shared/view-models'
import type { NexusCard } from '@shared/nexus-agent/cards'
import { findOf } from '@shared/nexus-agent/words'
import { type Silent, silentOf } from './silent'

// A session's stored events as the rows of its transcript. It reads each event once, and a row that did not change
// stays the same object, so a long session costs nothing to keep open.
//
// The rules for the folds and the words of tools are not in the shared core yet.

export type ToolState = 'running' | 'waiting' | 'done' | 'failed' | 'denied' | 'stopped'

export type Row =
  | { kind: 'user'; key: string; seq?: number; text: string; images: readonly Picture[]; from?: string; fromSession?: string; at?: string; sending?: 'sending' | 'unanswered' | 'failed'; error?: string; earlier?: readonly Version[]; midTurn?: true; finds?: string }
  | { kind: 'text'; key: string; text: string; streaming?: boolean }
  | { kind: 'thinking'; key: string; text: string; streaming?: boolean; ms?: number }
  | {
      kind: 'tool'
      key: string
      id: string
      name: string
      input: Record<string, unknown>
      state: ToolState
      output?: string
      truncated?: boolean
      /** What the person said to it: the answers to a question, or what to change in a plan. */
      answer?: string
      /** The pictures it answered with. */
      images?: readonly Picture[]
      /** When it began, in ms. What it waited for the person moves this on, so it does not count as its time. */
      began?: number
      /** How long it took, once it answered. */
      ms?: number
      /** What its sub-agent did. */
      children: readonly Row[]
    }
  | { kind: 'end'; key: string; seq: number; status: string; at?: string; durationMs?: number; costUsd?: number; error?: string; used?: Used }
  /** Another session's message to this one. The agent gets it at its next pause. */
  | { kind: 'inbox'; key: string; inbox: number; from: string; session?: string; relation: string; text: string; state: string }
  /** A voice call that ended. */
  | { kind: 'call'; key: string; length: string; startedAt?: number; acted: boolean; done: readonly string[]; turns: readonly { who: 'you' | 'nexus'; text: string }[] }
  /** What Nexus, the person's own agent, adds to an answer: a write that waits, something it remembered (src/shared/nexus-agent). */
  | { kind: 'nexus'; key: string; card: NexusCard }
  /** `cut`: Nexus closed, or its computer shut down, in the middle of a turn. `silent`: a watched command printed nothing for a while. */
  | { kind: 'note'; key: string; tone: 'quiet' | 'error'; text: string; detail?: string; cut?: Cut; silent?: Silent }

/** What cut a turn: Nexus died, the app was quit, or the computer shut down. */
export type Cut = 'closed' | 'quit' | 'machineStop'

/** A picture that a message carries, or any file of one that is on its way. Without `data`, the app cannot show it or send it again. */
export interface Picture {
  type: string
  data?: string
  name?: string
}

/** What an answer took: the model that wrote it, its tokens (0: not known), and the web pages that its searches read. */
export interface Used {
  model?: string
  tokens: number
  sources: readonly Source[]
}
export interface Source {
  url: string
  title: string
}

/** The pages a web search's answer lists: its `Links: [{title, url}]` line. */
export function sourcesOf(output: string): Source[] {
  const at = output.indexOf('Links: [')
  if (at < 0) return []
  try {
    const listed = JSON.parse(output.slice(at + 7, output.indexOf(']\n', at) + 1 || output.length)) as unknown
    return (Array.isArray(listed) ? listed : []).flatMap((one) => {
      const { url, title } = fields(one)
      return /^https?:\/\//.test(text(url)) ? [{ url: text(url), title: text(title) || text(url) }] : []
    })
  } catch {
    return []
  }
}

/** A message that a rewind replaced, with what the agent answered then. */
export interface Version {
  text: string
  answer: string
}

/** A message that waited when the engine or the agent went, and that no agent will read now. */
export interface Lost {
  seq: number
  text: string
  images: readonly Picture[]
  /** When the person sent it. */
  at?: string
}

/** The tool call that a permission prompt or a question is about. */
export interface Ask {
  id: string
  tool: string
  input: Record<string, unknown>
  description?: string
  /** What an app has to offer to answer it, such as `secret`. */
  feature?: string
  /** Its agent has a rule to save for good: the server says whether the person may choose that. */
  saves?: boolean
}

type ToolRow = Extract<Row, { kind: 'tool' }>

const SAVED = ['localSettings', 'projectSettings', 'userSettings']
const savesRule = (value: unknown): boolean => Array.isArray(value) && value.some((one: { raw?: { type?: string; behavior?: string; destination?: string } } | null) => one?.raw?.type === 'addRules' && one.raw.behavior === 'allow' && SAVED.includes(one.raw.destination ?? ''))

const pictures = (value: unknown): Picture[] =>
  (Array.isArray(value) ? value : []).map((one) => {
    const image = fields(one)
    return { type: text(image.mediaType), data: optional(image.data), name: optional(image.name) }
  })

/** Kinds that say nothing in the transcript. The store, the header or the sidebar read them. */
const SILENT = new Set(['session', 'modeChanged', 'task', 'backgroundTasks', 'connection', 'queueMove', 'inbox', 'watchTurn'])

const text = (value: unknown): string => (typeof value === 'string' ? value : '')
const optional = (value: unknown): string | undefined => (typeof value === 'string' ? value : undefined)
const number = (value: unknown): number | undefined => (typeof value === 'number' ? value : undefined)
const fields = (value: unknown): Record<string, unknown> => (typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {})

/** The engine starts no agent without the sandbox that is asked for. Nothing here offers to turn it off. */
export const NO_SANDBOX = "The agent didn't start because its sandbox couldn't be set up on this computer. Nothing was run."

/** The words of the notices from before the engine said what each one means (nexus-session-types notice/legacy.rs). */
const CUT_WORDS: Record<string, Cut> = {
  'Nexus closed while this session was working.': 'closed',
  'Stopped when Nexus quit.': 'quit',
  'Stopped when this machine shut down.': 'machineStop',
}

/** What a notice means. Its words are for the person and may change, so they count only where it says nothing else. */
function noticeOf(event: StoredEvent['event']): { forMakers: boolean; resumed: boolean; cut?: Cut } {
  const words = text(event.text)
  const kind = fields(event.noticeKind)
  const forMakers = event.audience === 'developer' || (!event.audience && words.startsWith('Terminal bypass ('))
  if (event.noticeKind) return { forMakers, resumed: kind.type === 'resumed', cut: kind.type === 'cut' ? (kind.by as Cut) : undefined }
  return { forMakers, resumed: /resuming your turn\.$/i.test(words), cut: CUT_WORDS[words] }
}

/** Both come from the same events, so most of what they hold is the same object. */
function equal(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true
  if (typeof a !== 'object' || typeof b !== 'object' || !a || !b) return false
  const [one, two] = [Object.entries(a), Object.entries(b)]
  return one.length === two.length && one.every(([key, value]) => key in b && equal(value, (b as Record<string, unknown>)[key]))
}

/** What a message says, without the app's own command. `finds`: that command. */
export const wordsOf = (text: string): { text: string; finds?: string } => {
  const find = findOf(text)
  return find ? { text: find, finds: text } : { text }
}

export class Timeline {
  rows: readonly Row[] = []
  /** The slash commands the agent offers now. */
  commands: readonly string[] = []
  /** What waited and was dropped, in the order it waited, until the same words are sent again. */
  lost: readonly Lost[] = []
  #seq = 0
  #top: string[] = []
  #nodes = new Map<string, Row>()
  #seqs = new Map<string, number>()
  /** The rows under each tool call, by the call's id. */
  #under = new Map<string, string[]>()
  /** The tool call each nested row is under. */
  #parent = new Map<string, string>()
  /** The calls whose children changed in this read. */
  #stale = new Set<string>()
  /** What each prompt asks about, by its request. */
  #asks = new Map<string, Ask>()
  /** When each call asked the person, in ms. */
  #asked = new Map<string, number>()
  #open = new Set<string>()
  /** What a rewind took away, until the message that replaces it comes. */
  #replaced: Version[] = []
  /** What the turn that runs has taken so far. */
  #used: { model?: string; tokens: number; sources: Source[] } = { tokens: 0, sources: [] }
  /** When the event before this one came: a thought took from then to its own. */
  #last = 0
  /** The turn that runs began before the first event, so what it took is not known. */
  #partial = false
  /** A message logged now was sent while the agent worked: it may still wait for its turn. */
  #inTurn = false
  /** Its last turn has no end. */
  get inTurn(): boolean {
    return this.#inTurn
  }
  /** The engine went on by itself with a turn it lost, and the person has not written since. */
  #resumed = false
  /** The next turn has its message already: one that just came, or the one that the engine goes on with. */
  #hasMessage = false
  /** Messages that waited and have their turn now. The agent says later that it read them (`read`). */
  #began = new Set<string>()
  /** Messages that wait until the person goes on. No turn begins with one of these. */
  #held = new Set<string>()
  /** The turn under way gave its message back to those that wait, before the agent had it. */
  #gaveBack = false
  /** When the turn under way began, in ms. */
  #turnAt = NaN
  /** The key a sent message had before its event came, by the event's `seq`. */
  #aliases = new Map<number, string>()

  /** `was`: the timeline this one takes the place of. `inTurn`: its events begin while a turn runs. */
  constructor(was?: Timeline, inTurn = false) {
    if (was) this.#aliases = was.#aliases
    this.#inTurn = this.#partial = inTurn
  }

  /** Takes the rows of `was` that say the same, so that what is on the screen does not draw again. */
  keep(was: Timeline) {
    const take = (row: Row) => {
      const now = this.#nodes.get(row.key)
      if (now && equal(now, row)) this.#nodes.set(row.key, row)
      if (row.kind === 'tool') row.children.forEach(take)
    }
    was.rows.forEach(take)
    this.rows = this.#top.map((key) => this.#nodes.get(key)!)
  }

  /** The row of the message at `seq` keeps the key it had while it was sent. */
  alias(seq: number, key: string) {
    this.#aliases.set(seq, key)
  }

  ask(request: string): Ask | undefined {
    return this.#asks.get(request)
  }

  /** The row on the first level that shows the event at `seq`, or the one before it. */
  rowAt(seq: number): string | undefined {
    let best: string | undefined
    let near = 0
    for (const [key, at] of this.#seqs) if (at <= seq && at > near) [best, near] = [key, at]
    for (let above = best && this.#parent.get(best); above; above = this.#parent.get(best!)) best = `tool:${above}`
    return best
  }

  /** The last event it read. An app whose store started over starts a new timeline. */
  get seq(): number {
    return this.#seq
  }

  /** Reads the events it has not read. */
  read(events: readonly StoredEvent[]) {
    const last = events.at(-1)?.seq ?? 0
    if (last <= this.#seq) return
    // `seq` grows by one, so the new events are at the end.
    const fresh = events.slice(-(last - this.#seq))
    this.#seq = last
    let changed = false
    for (const event of fresh) {
      changed = this.#take(event) || changed
      this.#last = Date.parse(event.at) || this.#last
    }
    this.#gather()
    if (changed) this.rows = this.#top.map((key) => this.#nodes.get(key)!)
  }

  #put(row: Row, seq: number, parent?: string) {
    const isNew = !this.#nodes.has(row.key)
    this.#nodes.set(row.key, row)
    if (isNew) {
      this.#seqs.set(row.key, seq)
      if (parent && this.#nodes.has(`tool:${parent}`)) {
        this.#parent.set(row.key, parent)
        const siblings = this.#under.get(parent)
        if (siblings) siblings.push(row.key)
        else this.#under.set(parent, [row.key])
      } else this.#top.push(row.key)
    }
    const above = this.#parent.get(row.key)
    if (above) this.#stale.add(above)
  }

  /** A changed row makes the call it is under a new object too: once for all the events of a read, and the deepest first. */
  #gather() {
    const depths = new Map<string, number>()
    for (let id of this.#stale) {
      const path = [id]
      for (let above = this.#parent.get(`tool:${id}`); above; above = this.#parent.get(`tool:${id}`)) path.push((id = above))
      path.forEach((one, at) => depths.set(one, path.length - at))
    }
    this.#stale.clear()
    for (const [id] of [...depths].sort(([, a], [, b]) => b - a)) {
      const call = this.#nodes.get(`tool:${id}`)
      if (call?.kind === 'tool') this.#nodes.set(call.key, { ...call, children: this.#under.get(id)!.map((key) => this.#nodes.get(key)!) })
    }
  }

  #tool(id: string, change: Partial<ToolRow>, seq: number): boolean {
    const row = this.#nodes.get(`tool:${id}`)
    if (row?.kind !== 'tool') return false
    this.#put({ ...row, ...change }, seq)
    if (change.state) this.#open[change.state === 'running' || change.state === 'waiting' ? 'add' : 'delete'](id)
    return true
  }

  /** Takes back the lines that said a turn was over, at the end of the log, once it turns out that it goes on. */
  #dropCut() {
    const gone = new Set<string>()
    for (let at = this.#top.length - 1; at >= 0; at--) {
      const row = this.#nodes.get(this.#top[at]!)!
      if (!(row.kind === 'note' && row.cut) && !(row.kind === 'end' && row.status === 'interrupted')) break
      gone.add(row.key)
    }
    if (gone.size) this.#remove((key) => gone.has(key))
  }

  /** An agent that gives a refusal as its answer and as its error says it twice. The end of the turn says it. */
  #dropEcho(error: unknown) {
    const words = text(error).trim()
    for (let at = this.#top.length - 1; words && at >= 0; at--) {
      const row = this.#nodes.get(this.#top[at]!)!
      if (row.kind === 'user') break
      if (row.kind === 'text' && row.text.trim() === words) return this.#remove((key) => key === row.key)
    }
  }

  /** Takes rows away, with what is under them. */
  #remove(gone: (key: string, seq: number) => boolean) {
    const drop = (key: string) => {
      const row = this.#nodes.get(key)
      this.#nodes.delete(key)
      this.#seqs.delete(key)
      this.#parent.delete(key)
      if (row?.kind !== 'tool') return
      this.#open.delete(row.id)
      this.#under.get(row.id)?.forEach(drop)
      this.#under.delete(row.id)
      this.#stale.delete(row.id)
    }
    const stays = this.#top.filter((key) => !gone(key, this.#seqs.get(key) ?? 0))
    const kept = new Set(stays)
    this.#top.filter((key) => !kept.has(key)).forEach(drop)
    this.#top = stays
  }

  /** The versions of the message at `seq`: its earlier ones, then itself. */
  #versionsAt(seq: number): Version[] {
    const at = this.#top.findIndex((key) => this.#nodes.get(key)?.kind === 'user' && this.#seqs.get(key) === seq)
    const row = this.#nodes.get(this.#top[at] ?? '')
    if (row?.kind !== 'user') return []
    const answer: string[] = []
    for (const key of this.#top.slice(at + 1)) {
      const next = this.#nodes.get(key)!
      if (next.kind === 'user') break
      if (next.kind === 'text') answer.push(next.text)
    }
    return [...(row.earlier ?? []), { text: row.text, answer: answer.join('\n\n') }]
  }

  #message(seq: unknown): Extract<Row, { kind: 'user' }> | undefined {
    const key = this.#aliases.get(Number(seq)) ?? `user:${String(seq)}`
    const row = this.#nodes.get(key)
    return row?.kind === 'user' ? row : undefined
  }

  /** A turn that begins with no message of its own answers the first one that waits, which goes after what happened since it was sent. */
  #beginWaiting(): boolean {
    const has = this.#hasMessage
    this.#hasMessage = false
    if (has) return false
    const key = this.#top.find((key) => {
      const row = this.#nodes.get(key)
      return row?.kind === 'user' && row.midTurn && !this.#began.has(key) && !this.#held.has(key)
    })
    if (!key) return false
    this.#began.add(key)
    this.#top = [...this.#top.filter((one) => one !== key), key]
    return true
  }

  /** A turn that failed says why, and the engine also logs it as an error, in either order. One row says it. */
  #said(kind: 'note' | 'end', words: unknown): boolean {
    const last = this.#nodes.get(this.#top.at(-1) ?? '')
    return !!text(words) && last?.kind === kind && (last.kind === 'end' ? last.error === words : last.text === words || last.detail === words)
  }

  #take({ seq, at, event }: StoredEvent): boolean {
    const parent = optional(event.parent)
    const id = text(event.id)
    const note = (words: string, tone: 'quiet' | 'error' = 'quiet', detail?: string) => {
      this.#put({ kind: 'note', key: `note:${seq}`, tone, text: words, detail }, seq)
      return true
    }
    switch (event.kind) {
      case 'usage': {
        // A sub-agent's tokens count, as in the cost, and its model is not the answer's.
        this.#used.tokens += ['inputTokens', 'outputTokens', 'cacheReadTokens', 'cacheWriteTokens'].reduce((sum, field) => sum + (number(event[field]) ?? 0), 0)
        if (!parent) this.#used.model = optional(event.model) ?? this.#used.model
        return false
      }
      case 'commands':
        this.commands = Array.isArray(event.commands) ? event.commands.filter((one) => typeof one === 'string') : []
        return false
      case 'user': {
        if (!this.#inTurn) this.#hasMessage = true
        // Messages of other sessions have events of their own.
        if (Array.isArray(event.inboxIds) && event.inboxIds.length > 0) return false
        this.#resumed = false
        const images = pictures(event.images)
        const earlier = this.#replaced.length ? this.#replaced : undefined
        this.#replaced = []
        const again = this.lost.findIndex((one) => one.text === event.text)
        if (again >= 0) this.lost = this.lost.toSpliced(again, 1)
        this.#put({ kind: 'user', key: this.#aliases.get(seq) ?? `user:${seq}`, seq, ...wordsOf(text(event.text)), images, from: optional(fields(event.from).title), fromSession: optional(fields(event.from).threadId), at, earlier, midTurn: this.#inTurn || undefined }, seq)
        return true
      }
      case 'inboxSent': {
        const from = fields(event.from)
        const inbox = Number(event.inboxId)
        this.#put({ kind: 'inbox', key: `inbox:${inbox}`, inbox, from: text(from.title) || 'another session', session: optional(from.threadId), relation: text(event.relation), text: text(event.text), state: 'pending' }, seq)
        return true
      }
      case 'inboxEdited':
      case 'inboxState': {
        const key = `inbox:${String(event.inboxId)}`
        const row = this.#nodes.get(key)
        if (row?.kind !== 'inbox') return false
        if (event.kind === 'inboxEdited') this.#put({ ...row, text: text(event.text) }, seq)
        else this.#put({ ...row, state: text(event.state) }, seq)
        // The agent has it now, so it goes after what happened while it waited.
        if (event.state === 'delivered') this.#top = [...this.#top.filter((one) => one !== key), key]
        return true
      }
      case 'text':
      case 'thinking':
        if (!text(event.text).trim()) return false
        // A thought took from the event before it to its own.
        this.#put({ kind: event.kind, key: `item:${id}`, text: text(event.text), ...(event.kind === 'thinking' && this.#last && Date.parse(at) - this.#last >= 1000 && { ms: Date.parse(at) - this.#last }) }, seq, parent)
        return true
      case 'tool': {
        // It can come twice for one call. The later one counts.
        const had = this.#nodes.get(`tool:${id}`) as ToolRow | undefined
        this.#put({ kind: 'tool', key: `tool:${id}`, id, name: text(event.name), input: fields(event.input), state: had?.state ?? 'running', began: had?.began ?? Date.parse(at), children: had?.children ?? [] }, seq, parent)
        if (!had) this.#open.add(id)
        return true
      }
      case 'toolResult': {
        const call = this.#nodes.get(`tool:${id}`) as ToolRow | undefined
        const denied = call?.state === 'denied'
        if (call && /^(web_?search)$/i.test(call.name)) {
          const known = new Set(this.#used.sources.map(({ url }) => url))
          this.#used.sources.push(...sourcesOf(text(event.output)).filter(({ url }) => !known.has(url)))
        }
        return this.#tool(id, { state: denied ? 'denied' : event.isError ? 'failed' : 'done', ...(call?.began && !denied && { ms: Math.max(0, Date.parse(at) - call.began) }), output: text(event.output), truncated: event.truncated === true, ...(pictures(event.images).length && { images: pictures(event.images) }) }, seq)
      }
      case 'approval': {
        const tool = text(event.toolUseId)
        this.#asked.set(tool, Date.parse(at))
        this.#asks.set(text(event.requestId), { id: tool, tool: text(event.tool), input: fields(event.input), description: optional(event.description), feature: optional(event.feature), ...(savesRule(event.suggestions) && { saves: true }) })
        return this.#tool(tool, { state: 'waiting' }, seq)
      }
      case 'approvalResolved': {
        const ask = this.#asks.get(text(event.requestId))
        const denied = event.decision === 'deny'
        // What the person said stays: the answers to a question, and what to change in a plan.
        const said = (ask?.tool === 'AskUserQuestion' && !denied) || (ask?.tool === 'ExitPlanMode' && denied) ? optional(event.message) : undefined
        const call = this.#nodes.get(`tool:${ask?.id ?? ''}`) as ToolRow | undefined
        const waited = Date.parse(at) - (this.#asked.get(ask?.id ?? '') ?? Date.parse(at))
        return this.#tool(ask?.id ?? '', { state: denied ? 'denied' : 'running', ...(call?.began && { began: call.began + waited }), ...(said && { answer: said }) }, seq)
      }
      case 'setup': {
        const key = `tool:${id}`
        const had = this.#nodes.get(key) as ToolRow | undefined
        const state = event.status === 'running' ? 'running' : event.status === 'failed' ? 'failed' : 'done'
        const began = had?.began ?? Date.parse(at)
        this.#put({ kind: 'tool', key, id, name: 'Setup', input: { command: event.command }, state, output: (had?.output ?? '') + text(event.output), began, ...(state !== 'running' && had && { ms: Date.parse(at) - began }), children: [] }, seq)
        return true
      }
      case 'turnStart':
        this.#turnAt = Date.parse(at)
        this.#inTurn = true
        this.#partial = this.#gaveBack = false
        return this.#beginWaiting()
      case 'turnEnd': {
        // The end of a turn that never did anything, between a restart and the turn that goes on.
        if ((this.#resumed || this.#gaveBack) && event.status === 'interrupted' && !number(event.durationMs) && !this.#used.tokens) return ((this.#inTurn = this.#gaveBack = false), false)
        this.#inTurn = false
        // The engine counts from when a message was taken, so one that waited would count its waiting.
        const took = Date.parse(at) - this.#turnAt
        const reported = number(event.durationMs)
        const durationMs = reported !== undefined && took > 0 ? Math.min(reported, took) : reported
        this.#turnAt = NaN
        for (const open of [...this.#open]) this.#tool(open, { state: 'stopped' }, seq)
        const used = this.#partial ? { ...this.#used, tokens: 0, sources: [] } : this.#used
        this.#partial = false
        this.#used = { tokens: 0, sources: [] }
        this.#dropEcho(event.error)
        this.#put({ kind: 'end', key: `end:${text(event.turnId)}`, seq, at, used, status: text(event.status), durationMs, costUsd: number(event.costUsd), error: this.#said('note', event.error) ? undefined : optional(event.error) }, seq)
        return true
      }
      case 'agentSwitched':
        // Nexus's own agent takes over only until the plan resets, and the engine says until when and who pays.
        if ([event.from, event.to].includes('nexus') && text(event.text)) return note(text(event.text))
        return note(`Switched to ${text(event.to) || text(event.agent) || 'another agent'}`)
      case 'notice': {
        const { forMakers, resumed, cut } = noticeOf(event)
        // Such as a command that ran outside the shared terminal. The person can do nothing with it.
        if (forMakers) return false
        // Its card asks for it while it waits, and after that there is nothing to do.
        if (fields(event.noticeKind).type === 'signInWait') return false
        // The engine picks up a turn it lost (nexus-workbench restart_resume.rs): that one line is all there is to say.
        if (resumed) {
          this.#dropCut()
          this.#resumed = this.#hasMessage = true
        }
        // What it could not reopen is its own affair, and the turn goes on.
        if (this.#resumed && /couldn't reopen its saved copy/.test(text(event.text))) return false
        // Messages that waited are over the box (lost.ts): nothing has to be typed or sent again.
        if (this.lost.length > 0 && /before it read your last .*Send (it|them) again/.test(text(event.text))) return false
        const silent = silentOf(fields(event.noticeKind), text(event.text))
        this.#put({ kind: 'note', key: `note:${seq}`, tone: 'quiet', text: text(event.text), cut, ...(silent && { silent }) }, seq)
        return true
      }
      case 'error':
        if (event.code === 'agent_sandbox_unavailable') {
          const last = this.#nodes.get(this.#top.at(-1) ?? '')
          if (last?.kind === 'end' && this.#said('end', event.text)) return this.#put({ ...last, error: NO_SANDBOX }, seq), true
          return note(NO_SANDBOX, 'error', optional(event.text))
        }
        if (this.#said('end', event.text)) return false
        return note(text(event.text) || 'Something went wrong.', 'error', optional(event.detail))
      case 'revert':
        return note(`Put ${Number(event.files)} ${event.files === 1 ? 'file' : 'files'} back`)
      case 'receipt':
        return note(`Receipt: ${optional(event.amount) ?? 'purchase'} at ${text(event.merchant)}`)
      case 'voiceCall':
        // An older one has its line only.
        if (!Array.isArray(event.done) || !Array.isArray(event.turns) || !text(event.length)) return note(`Voice call: ${text(event.line)}`)
        this.#put({ kind: 'call', key: `call:${seq}`, length: text(event.length), startedAt: number(event.startedAt), acted: event.acted === true, done: event.done.map(text).filter(Boolean), turns: event.turns.map(fields).flatMap(({ who, text: words }) => (text(words) ? [{ who: who === 'you' ? ('you' as const) : ('nexus' as const), text: text(words) }] : [])) }, seq)
        return true
      case 'nexusCard':
        // The same id again: what came of it takes its place.
        this.#put({ kind: 'nexus', key: `nexus:${id}`, card: event.card as NexusCard }, seq)
        return true
      case 'nexusSources':
        this.#used.sources.push(...(event.sources as Source[]))
        return false
      case 'rewind': {
        // The conversation starts again before that message.
        const before = Number(event.before)
        this.#inTurn = false
        this.#replaced = this.#versionsAt(before)
        this.#remove((_, from) => from >= before)
        if (this.lost.some((one) => one.seq >= before)) this.lost = this.lost.filter((one) => one.seq < before)
        return true
      }
      case 'queueCancel':
      case 'queueDropped': {
        const row = this.#message(event.seq)
        // Nobody read it, and the person did not take it back: its words are still theirs to send.
        if (row && event.kind === 'queueDropped') this.lost = [...this.lost, { seq: Number(event.seq), text: row.text, images: row.images, at: row.at }]
        if (row) this.#remove((key) => key === row.key)
        return !!row
      }
      case 'queueEdit': {
        const row = this.#message(event.seq)
        if (row) this.#put({ ...row, text: text(event.text) }, seq)
        return !!row
      }
      // Held: it waits for the person, also when its turn had begun and Stop came before the agent had it. Let go: its
      // own turn comes next. It shows there once the queue has it no more (`withoutWaiting`), which is a moment later.
      case 'queueNoticeHold': {
        const row = this.#message(event.seq)
        if (!row) return false
        if (event.held === true) {
          this.#held.add(row.key)
          this.#began.delete(row.key)
          this.#gaveBack = this.#inTurn
          if (row.midTurn) return false
          this.#put({ ...row, midTurn: true }, seq)
          return true
        }
        this.#held.delete(row.key)
        this.#top = [...this.#top.filter((key) => key !== row.key), row.key]
        return true
      }
      // Sent into the turn, or let go after a stop: the engine says so in one of these.
      case 'queueSteer':
      case 'queueDelivered':
      case 'read': {
        // The engine sent one after all that it had dropped.
        const back = this.lost.find((one) => one.seq === Number(event.seq))
        if (back) {
          this.lost = this.lost.filter((one) => one !== back)
          this.#put({ kind: 'user', key: `user:${back.seq}`, seq: back.seq, text: back.text, images: back.images, at: back.at }, back.seq)
          return true
        }
        // The agent got it now, so it goes after what happened since it was sent.
        const row = this.#message(event.seq)
        if (event.kind === 'read' && !row?.midTurn) return false
        if (row) {
          this.#top = [...this.#top.filter((key) => key !== row.key), row.key]
          this.#put({ ...row, midTurn: undefined }, seq)
        }
        return !!row
      }
      default: {
        if (SILENT.has(event.kind)) return false
        return note(eventNote({ ...event }, () => false) ?? '')
      }
    }
  }
}
