import { VIDEO } from '@shared/film/video'
import type { AccountChanged, Project, SessionRow, SessionsChanged, UiRequest } from '@shared/nexus-kit/protocol/types'
import { Client, type Transport, type Watch, type WatchItem } from '@shared/nexus-kit/protocol/client'
import { AccountList, SessionList } from '@shared/nexus-kit/protocol/session-store'
import type { News, SessionNews } from '@shared/news'
import { asksIn, type Asked } from '@shared/askWords'
import { WRITE_FEATURE } from '@shared/nexus-agent/words'
import { interrupt, keepThenStop } from '@shared/stop'
import type { HostToMain } from '@shared/ipc'
import { type CoreServer, heldTransport } from './core'
import { log } from './log'
import { countAtWork, lookAt, near } from './atWork'

// The sessions as main needs them while every window is closed. One connection to each server, beside the windows' own:
// a window that is open or not then makes no difference to a notification.

type Name = SessionNews['server']
interface Source {
  client: Client
  sessions: SessionList
  /** The engine does not know yet whose sign-in it has, so sessions can be missing. */
  unsure: boolean
  projects: readonly Project[]
  watches: Watch[]
  prompts: Map<string, { waiting: number; list: SessionNews['prompts']; known: boolean }>
  /** The sessions at work, and those whose turn ended a moment ago: a row does not say how. */
  busy: Set<string>
  ending: Set<string>
  /** How the last turn ended, where it did not end well. */
  ends: Map<string, End>
}
/** `error`: why, in the agent's words. */
type End = { status: string; error: string | null }
type Tool = Extract<HostToMain, { kind: 'tool' | 'tool-over' }>
interface WaitingTool {
  source: Source
  session: string
  listed: boolean
  video?: { command: string; expires: ReturnType<typeof setTimeout>; reply?: { answer: unknown } }
}

export class NewsWatch {
  readonly #sources = new Map<Name, Source>()
  /** Browser and Video tools the agents wait for. `listed`: the session's prompts had it once, so its absence means it is over. */
  readonly #tools = new Map<string, WaitingTool>()
  #timer: ReturnType<typeof setTimeout> | undefined

  constructor(
    private readonly version: string,
    private readonly transport: (open: () => ReturnType<CoreServer['open']>) => Transport,
    private readonly tell: (news: News) => void,
    private readonly tool: (tool: Tool) => void,
  ) {}

  start(name: Name, server: CoreServer | Transport) {
    this.stop(name)
    const away = 'token' in server ? server : undefined
    const tokens = away && (async () => {
      const token = await away.token()
      if (token === null) throw new Error('Signed out.')
      return token
    })
    const receive = (request: UiRequest) => this.#asked(source, request)
    // A sign-in comes from a cloud machine's command, through the engine or Nexus's cloud (src/main/web/signIn.ts).
    const signIn = name === 'local' || name === 'cloud' ? { signIn: receive } : {}
    const screenWork = VIDEO && name === 'local' ? { browser: receive, video: receive, ...signIn } : { browser: receive, ...signIn }
    const client = new Client({ client: { name: 'nexus-desktop-electron-news', version: this.version }, tokens, screenWork }, away ? heldTransport(away, this.transport(() => away.open())) : (server as Transport))
    const source: Source = { client, sessions: new SessionList(), unsure: false, projects: [], watches: [], prompts: new Map(), busy: new Set(), ending: new Set(), ends: new Map() }
    this.#sources.set(name, source)
    source.watches.push(
      client.watchSessions({ details: true }, (item: WatchItem<SessionsChanged>) => {
        if (item.kind === 'started') {
          source.sessions.watchAgain()
          if (name === 'local') void this.#projects(source)
        } else if (item.kind === 'push') {
          const [was, now] = [source.unsure, !!item.push.personUnknown]
          source.unsure = now
          if (!source.sessions.apply(item.push) && was === now) return
          this.#readEnds(source)
          this.#readPrompts(source)
          this.#soon()
        }
      }),
    )
    if (name === 'cloud') {
      const account = new AccountList()
      source.watches.push(
        client.watchAccount((item: WatchItem<AccountChanged>) => {
          if (item.kind === 'started') account.watchAgain()
          else if (item.kind === 'push' && account.apply(item.push)) {
            source.projects = account.projects
            this.#soon()
          }
        }),
      )
    }
  }

  /** It watches that server now. */
  has(name: Name): boolean {
    return this.#sources.has(name)
  }

  stop(name: Name) {
    const source = this.#sources.get(name)
    if (!source) return
    this.#sources.delete(name)
    for (const [id, tool] of this.#tools) if (tool.source === source) this.#over(id)
    for (const watch of source.watches) watch.end()
    source.client.close()
    this.#soon()
  }

  /** After sleep: each connection is tried at once. */
  woke() {
    for (const { client } of this.#sources.values()) client.reconnect()
  }

  /** How many agents of this computer work now, without those that another one started. Null: the engine doesn't say. 0 without an engine. */
  async atWork(): Promise<number | null> {
    const source = this.#sources.get('local')
    return source ? countAtWork(lookAt(source.client)).catch(() => null) : 0
  }

  /** Stops the agents that work on this computer. Their sessions stay. */
  async stopAgents(): Promise<void> {
    const source = this.#sources.get('local')
    if (!source) return
    const rows = (await lookAt(source.client)().catch(() => source.sessions.rows)).filter(near)
    await Promise.all(rows.map(({ id }) => this.#stop('local', source.client, id)))
    log('info', `quit: ${rows.length} sessions stopped`)
  }

  stopSession(session: string) {
    const found = [...this.#sources].find(([, { sessions }]) => sessions.rows.some(({ id }) => id === session))
    if (found) void this.#stop(found[0], found[1].client, session)
  }

  /** Gateway keeps what waits by itself. */
  async #stop(name: Name, client: Client, session: string) {
    const stop = () => interrupt(client, session)().catch((error: Error) => log('warn', `stop: ${error.message}`))
    if (name !== 'local') await stop()
    else if (!(await keepThenStop(client, session, stop))) log('warn', 'stop: a waiting message could not be held')
  }

  /** "Allow once" on a notification. A request answered elsewhere since is left as it is. */
  allow(session: string, requestId: string) {
    const source = [...this.#sources.values()].find(({ sessions }) => sessions.rows.some(({ id }) => id === session))
    source?.client.call('answerSessionPrompt', { session, requestId, decision: 'allow', idempotencyKey: Client.newKey() }).catch((error: Error) => log('warn', `allow: ${error.message}`))
  }

  // ---- Browser and Video tools -------------------------------------------------------------------------------------------

  #asked(source: Source, { id, session, feature, command, args }: UiRequest) {
    // The engine sends one that waits again after each reconnect.
    const which = feature === 'browser' ? 'browser' : feature === 'video' ? 'video' : feature === 'signIn' ? 'signIn' : null
    if (!which || !session || typeof session !== 'string' || !id || typeof command !== 'string') return
    const previous = this.#tools.get(id)
    if (which === 'video' && command === 'video_cancel') {
      if (previous?.video && previous.source === source && previous.session === session) this.#over(id)
      return
    }
    if (previous) {
      // The connection may have dropped after an export started but before the engine received its id.
      if (which === 'video' && previous.source === source && previous.session === session && previous.video?.command === command && previous.video.reply)
        this.#reply(id, previous, previous.video.reply.answer)
      return
    }
    // Video has no prompt to disappear when the engine stops waiting.
    const video = which === 'video' ? { command, expires: setTimeout(() => this.#over(id), 45_000) } : undefined
    this.#tools.set(id, { source, session, listed: false, video })
    this.tool({ kind: 'tool', feature: which, id, session, tool: command, args: video ? args : args ?? {} })
  }
  /** `error`: the app could not do it. The protocol has a field of its own for that. */
  answer(id: string, answer: unknown, error?: string) {
    const tool = this.#tools.get(id)
    if (!tool || tool.video?.reply) return
    if (tool.video) tool.video.reply = { answer }
    else this.#tools.delete(id)
    this.#reply(id, tool, answer, error)
  }
  #reply(id: string, tool: WaitingTool, answer: unknown, error?: string) {
    tool.source.client.call('answerUiRequest', error ? { request: id, error } : { request: id, answer }).then(() => {
      if (tool.video && this.#tools.get(id) === tool) this.#over(id)
    }, (error: Error) => log('warn', `a session tool: ${error.message}`))
  }
  #over(id: string) {
    const tool = this.#tools.get(id)
    clearTimeout(tool?.video?.expires)
    this.#tools.delete(id)
    if (tool && !tool.video?.reply) this.tool({ kind: 'tool-over', id })
  }
  #readTools(session: string, prompts: readonly { requestId: string }[]) {
    for (const [id, tool] of this.#tools) {
      if (tool.video || tool.session !== session) continue
      if (prompts.some(({ requestId }) => requestId === id)) tool.listed = true
      else if (tool.listed) this.#over(id)
    }
  }

  async #projects(source: Source) {
    const answer = await source.client.call('listProjects', {}).catch(() => undefined)
    if (!answer) return
    source.projects = answer.projects
    this.#soon()
  }

  /** A turn is over: ask how it ended. Until the answer is here, the session still counts as at work. */
  #readEnds(source: Source) {
    const { busy, ending, ends } = source
    for (const row of source.sessions.rows) {
      if (row.busy) {
        busy.add(row.id)
        ending.delete(row.id)
        ends.delete(row.id)
      } else if (busy.delete(row.id)) {
        ending.add(row.id)
        const over = (end?: End) => {
          // It works again since.
          if (!ending.delete(row.id)) return
          if (end) ends.set(row.id, end)
          this.#soon()
        }
        lastEnd(source.client, row.id).then(over, () => over())
      }
    }
  }

  /** A row says how many prompts wait, not what they ask. */
  #readPrompts(source: Source) {
    for (const { id, openPrompts } of source.sessions.rows) {
      const known = source.prompts.get(id)
      if (openPrompts === 0) {
        source.prompts.delete(id)
        this.#readTools(id, [])
      }
      else if (known?.waiting !== openPrompts) {
        const entry = { waiting: openPrompts, list: known?.list ?? [], known: false }
        source.prompts.set(id, entry)
        source.client.call('getSession', { session: id }).then(
          async ({ prompts }) => {
            this.#readTools(id, prompts)
            // An app answers a Browser, Video or window request by itself, in a moment. The person has nothing to do. A
            // sign-in is the person's, but its tab in the Browser tells them of it.
            const open = prompts.filter(({ kind, feature }) => kind !== 'ui' || feature === 'secret' || feature === WRITE_FEATURE)
            const inputs = await requests(source.client, id).catch(() => new Map<string, Asked>())
            entry.list = open.map(({ requestId, summary }) => {
              const about = inputs.get(requestId)
              return about ? { id: requestId, summary: about.body, kind: about.kind, allow: about.allow } : { id: requestId, summary }
            })
            entry.known = true
            this.#soon()
          },
          () => {
            entry.list = [{ id: `${id}/${openPrompts}`, summary: '' }]
            entry.known = true
            this.#soon()
          },
        )
      }
    }
  }

  /** Many changes in one go are one message. */
  #soon() {
    if (this.#timer) return
    this.#timer = setTimeout(() => {
      this.#timer = undefined
      this.tell(this.#news())
    }, 60)
  }

  #news(): News {
    const sessions = new Map<string, SessionNews>()
    // The engine knows its own sessions best.
    for (const name of ['nexus', 'cloud', 'local'] as const) {
      const source = this.#sources.get(name)
      for (const row of source?.sessions.rows ?? []) sessions.set(row.id, newsOf(row, name, source!))
    }
    const loaded = (name: Name) => {
      const source = this.#sources.get(name)
      return !!source?.sessions.loaded && !source.unsure
    }
    return { loaded: { local: loaded('local'), cloud: loaded('cloud'), nexus: loaded('nexus') }, sessions: [...sessions.values()] }
  }
}

/** What each recent request asks, from its event. A prompt itself says one line only. */
async function requests(client: Client, session: string): Promise<Map<string, Asked>> {
  const { head } = await client.call('listSessionEvents', { session, after: 0, limit: 1 })
  const { events } = await client.call('listSessionEvents', { session, after: Math.max(0, head - 200), limit: 200 })
  return asksIn(events.map(({ event }) => event))
}

/** The end of a session's last turn. Messages from the queue can start more turns in one go, so it is read from the log's end. */
async function lastEnd(client: Client, session: string): Promise<End | undefined> {
  const { head } = await client.call('listSessionEvents', { session, after: 0, limit: 1 })
  const { events } = await client.call('listSessionEvents', { session, after: Math.max(0, head - 20), limit: 20 })
  const end = events.map(({ event }) => event as { kind?: unknown; status?: unknown; error?: unknown }).findLast(({ kind }) => kind === 'turnEnd')
  return end && { status: String(end.status), error: typeof end.error === 'string' ? end.error : null }
}

const AGENTS: Record<string, string> = { claude: 'Claude Code', codex: 'Codex', nexus: 'Nexus' }

function newsOf(row: SessionRow, server: Name, source: Source): SessionNews {
  // A request is only counted: it can be told of, and answered nowhere but in the session.
  const requests = Array.from({ length: row.details?.openRequests ?? 0 }, (_, at) => ({ id: `${row.id}/request/${at}`, summary: 'Asked for your yes' }))
  const prompts = [...(source.prompts.get(row.id)?.list ?? []), ...requests]
  return {
    id: row.id,
    title: row.name?.trim() || row.title.trim() || 'Untitled session',
    project: source.projects.find(({ id }) => id === row.project)?.name ?? null,
    server,
    child: !!row.parent,
    archived: row.archived,
    busy: row.busy || source.ending.has(row.id),
    failed: row.state === 'failed' || source.ends.get(row.id)?.status === 'error',
    error: source.ends.get(row.id)?.error ?? null,
    stopped: source.ends.get(row.id)?.status === 'interrupted',
    settling: row.openPrompts > 0 && !source.prompts.get(row.id)?.known,
    prompts,
    waiting: prompts.length,
    actedAt: Date.parse(row.actedAt ?? row.createdAt),
    by: [row.agent && (AGENTS[row.agent] ?? row.agent), row.model].filter(Boolean).join(' · ') || null,
  }
}
