import WebSocket from 'ws'
import type { Project } from '../../src/shared/nexus-kit/protocol/types'
import type { Agent } from './agent'
import { Asks } from './asks'
import { Branching } from './branching'
import type { Git } from './git'
import { Pictures } from './pictures'
import { TerminalList } from './terminalList'
import type { Clones } from './clones'
import type { Notes } from './notes'
import type { Pushed } from './pushed'
import { FINISHES, finish } from './finish'
import { MergeBack, type OwnBranch } from './mergeBack'
import type { Plans } from './plans'
import { rewind } from './rewind'
import { Refused } from './routes'
import { SignInWaits } from './signInWaits'
import { SlowStarts } from './slowStarts'

// The fake server takes one connection at a time, and a real one takes many: two windows, and the app's own list for
// notifications. So all clients of a world share one connection here. Each keeps its own call ids and subscriptions.

interface Frame {
  id?: number
  call?: string
  args?: Record<string, unknown>
  hello?: { features?: string[]; [field: string]: unknown }
  ok?: { sub?: number }
  error?: unknown
  event?: string
  sub?: number
  payload?: { id?: string; feature?: string }
}
interface Client {
  socket: WebSocket
  features: string[]
  /** It got its hello. */
  up: boolean
  early: string[]
}

/** What a cloud machine from before these calls refuses (../worlds/older-machine.ts). */
const NOT_ON_OLDER = ['startFromSession', 'compactSession', 'changeTask', 'changeSessionWorktree', 'getProjectCommands', 'setProjectCommands', 'getPullRequest', 'changePullRequest']
/** What a client of a world can offer. The server hears all of it, so the hub checks who offered what. */
const OFFERED = ['browser', 'secret', 'customAgents']

/** The calls that only the machine answers (Gateway core_socket/workspace). */
const ON_THE_MACHINE = /^(listSessionFiles|searchSessionFiles|readSessionFile|getSessionChanges|getSessionDiff|getSessionGit|listSessionDiffs|watchSessionChanges|runSessionGit|writeSessionFile|openSessionPullRequest|openTerminal|listTerminals|watchTerminals|writeTerminal|resizeTerminal|watchTerminal)$/

export class Hub {
  #server?: WebSocket
  /** The server's answer to the first hello, for the clients after it. */
  #hello?: string
  readonly #clients = new Set<Client>()
  readonly #calls = new Map<number, { client: Client; id: number; call: string; terminal?: string; session?: string; args?: Record<string, unknown> }>()
  readonly #subs = new Map<number, Client>()
  /** For `npm run memory`: what is watched and who is there. */
  get held() {
    return { subscriptions: this.#subs.size, clients: this.#clients.size }
  }
  readonly #early = new Map<number, string[]>()
  /** Requests to an app that nobody answered. */
  readonly #asked = new Map<string, { text: string; feature: string }>()
  readonly #pictures = new Pictures()
  readonly #terminalList = new TerminalList((call, args) => this.#ask(call, args))
  readonly #branching = new Branching()
  readonly #asks = new Asks()
  readonly #mergeBack: MergeBack
  readonly #starts?: SlowStarts
  #signIns?: SignInWaits
  /** Sessions that wait for a sign-in. Answers what tells that the login of one is there. */
  waitsForSignIn(waits: Record<string, string>, sleeps: (session: string) => boolean) {
    const signIns = (this.#signIns = new SignInWaits(waits, (session) => (this.#late(JSON.stringify({ event: 'row', payload: { session } })), void this.agent.starts(session)), sleeps))
    return (session: string) => signIns.signedIn(session)
  }
  /** What an upload's answer goes to, by the call's id. */
  readonly #uploads = new Map<number, (ok: unknown) => void>()
  #next = 1
  /** By session, until when its machine is away. */
  readonly #away = new Map<string, number>()
  /**
   * The engine on the machine of `session` starts again, as Gateway tells it: the machine is "not online" for `ms`, and
   * what only the machine can answer is refused. What Gateway answers itself, such as a message, goes on.
   */
  restart(session: string, ms: number) {
    this.#away.set(session, Date.now() + ms)
    this.pushed?.restart(session, ms)
  }
  /** Sessions whose next watch is refused. */
  unread = new Set<string>()
  /** Sessions whose machine is older than this server. */
  olderMachines = new Set<string>()
  /** Features that this server has beyond the engine's fake. */
  adds: string[] = []

  constructor(
    private readonly url: string,
    private readonly agent: Agent,
    private readonly change: (frame: string) => string,
    private readonly git?: Git,
    private readonly listDelay = 0,
    private readonly pushed?: Pushed,
    private readonly plans?: Plans,
    private readonly clones?: Clones,
    branches: Record<string, OwnBranch> = {},
    private readonly lacks: readonly string[] = [],
    /** What the person set before, one change after the other. */
    private readonly before: readonly { call: string; args: object }[] = [],
    private readonly filesBack?: object,
    private readonly notes?: Notes,
    startStep?: number,
    /** What the REST side of Gateway made of the listed projects. As there, only a call tells it at once. */
    private readonly projectsNow?: (listed: Project[]) => Project[],
    keepsWaiting = false,
  ) {
    if (pushed && startStep !== undefined) this.#starts = new SlowStarts(startStep, pushed, (frame) => this.#late(frame), keepsWaiting)
    this.#mergeBack = new MergeBack(branches, (session, text) => this.agent.emit(session, { kind: 'notice', text }))
    if (plans) {
      plans.send = (call, args) => void this.#ask(call, args)
      plans.notice = async (session, text) => void (await this.agent.emit(session, { kind: 'notice', text }))
    }
  }

  join(socket: WebSocket) {
    const client: Client = { socket, features: [], up: false, early: [] }
    this.#clients.add(client)
    socket.on('message', (data) => this.#from(client, String(data)))
    socket.on('close', () => {
      this.#clients.delete(client)
      for (const [sub, owner] of this.#subs) {
        if (owner !== client) continue
        this.#subs.delete(sub)
        this.#send({ id: this.#next++, call: 'unwatch', args: { sub } })
      }
    })
  }

  #from(client: Client, text: string) {
    const frame = JSON.parse(text) as Frame
    if (frame.hello) {
      client.features = frame.hello.features ?? []
      if (this.#hello) return this.#welcome(client)
      if (!this.#server) this.#open(frame.hello)
      return
    }
    if (!client.up) return void client.early.push(text)
    const wants = this.#asked.get(String(frame.args?.[frame.call === 'answerUiRequest' ? 'request' : 'requestId']))?.feature
    if (wants && /^answer/.test(frame.call ?? '') && !client.features.includes(wants)) {
      const error = { code: 'feature_required', message: `Only the owner's Nexus app that offers ${wants} may answer this.` }
      return void client.socket.send(JSON.stringify({ id: frame.id, error }))
    }
    if (frame.id === undefined || !frame.call) return void this.#server?.send(text)
    if (frame.call === 'watchSession' && this.unread.delete(String(frame.args?.session))) return void client.socket.send(JSON.stringify({ id: frame.id, error: { type: 'invalid_request_error', code: 'history_unreadable', message: 'The machine sent no history.' } }))
    if (this.olderMachines.has(String(frame.args?.session)) && NOT_ON_OLDER.includes(frame.call)) {
      const error = { type: 'invalid_request_error', code: 'unknown_call', message: `This session's machine is older, and does not do ${frame.call} yet.` }
      return void client.socket.send(JSON.stringify({ id: frame.id, error }))
    }
    const asks = frame.args?.session as string | undefined
    if (asks && ON_THE_MACHINE.test(frame.call ?? '') && (this.#away.get(asks) ?? 0) > Date.now()) {
      const error = { type: 'server_error', code: 'host_offline', message: "This session's machine is not connected now. Send the session a message to wake it." }
      return void client.socket.send(JSON.stringify({ id: frame.id, error }))
    }
    if (this.pushed?.answer(frame, (answer) => client.socket.send(answer))) return
    if (this.#terminalList.answer(frame, client.socket)) return
    const ended = this.#starts?.refuses(frame.call, String(frame.args?.session))
    if (ended) return void client.socket.send(JSON.stringify({ id: frame.id, error: ended }))
    if (this.#starts && frame.call === 'cancelSessionStart') {
      if (!this.#starts.going(String(frame.args?.session))) return void client.socket.send(JSON.stringify({ id: frame.id, error: { type: 'invalid_request_error', code: 'session_started', message: 'This session has started.', param: 'session' } }))
      // The engine's fake has started it long ago (./slowStarts.ts).
      frame.call = 'deleteSession'
    }
    this.#signIns?.asked(frame.call, String(frame.args?.session))
    if (this.clones?.answer(frame, (answer) => client.socket.send(answer))) return
    const listed = this.#asks.answer(frame)
    if (listed) return void client.socket.send(JSON.stringify({ id: frame.id, ...listed }))
    if (frame.call === 'sendSessionMessage') this.#asks.said(String(frame.args?.session), String(frame.args?.text))
    if (frame.call === 'sendSessionMessage' && String(frame.args?.text).includes('add an agent')) void this.agent.proposes(String(frame.args?.session))
    if (frame.call === 'sendSessionMessage' && String(frame.args?.text).includes('publish a page')) void this.#publish(String(frame.args?.session))
    if (frame.call === 'rewindSession' || (this.filesBack && frame.call === 'rewindSessionWithFiles')) {
      const asked = frame.id
      if (frame.args?.dryRun) return void client.socket.send(JSON.stringify({ id: asked, ok: this.filesBack }))
      return void rewind(frame.args ?? {}, (call, args) => this.#ask(call, args), (session, event) => this.agent.emit(session, event)).then((answer) => client.socket.send(JSON.stringify({ id: asked, ...answer, ...(answer.ok && frame.call !== 'rewindSession' && { ok: this.filesBack }) })))
    }
    const noted = this.notes?.answer(frame.call, frame.args ?? {}, (call, args) => this.#ask(call, args))
    if (noted) {
      const asked = frame.id
      return void noted.then((answer) => client.socket.send(JSON.stringify({ id: asked, ...answer })))
    }
    const own = this.#mergeBack.answer(frame.call, frame.args ?? {}, (call, args) => this.#ask(call, args))
    if (own) {
      const asked = frame.id
      return void own.then((answer) => client.socket.send(JSON.stringify({ id: asked, ...answer })))
    }
    if (frame.call === 'finishSession' && FINISHES.includes(String(frame.args?.how))) {
      const asked = frame.id
      return void finish(frame.args ?? {}, (call, args) => this.#ask(call, args), (session, event) => this.agent.emit(session, event)).then((answer) => client.socket.send(JSON.stringify({ id: asked, ...answer })))
    }
    const forks = frame.call === 'startFromSession' && (frame.args?.start as { kind?: string } | undefined)?.kind === 'fork'
    if (forks || (frame.call === 'changeSessionWorktree')) {
      const asked = frame.id
      const branch = forks ? this.#branching.fork : frame.args?.change === 'remove' ? this.#branching.remove : this.#branching.move
      return void branch.call(this.#branching, frame.args ?? {}, (call, args) => this.#ask(call, args), (session, event) => this.agent.emit(session, event)).then((answer) => client.socket.send(JSON.stringify({ ...answer, id: asked })))
    }
    // A real computer adds any folder. The engine's fake has one, so that one stands in for the empty workspace.
    if (frame.call === 'addProject' && /(^~\/nexus|\/nexus-electron\/workspace)$/.test(String(frame.args?.folder))) frame.args = { ...frame.args, folder: '$var:folder' }
    if (frame.call === 'removeProject') {
      const asked = frame.id
      return void this.#removeProject(frame.args ?? {}).then((answer) => client.socket.send(JSON.stringify({ ...answer, id: asked })))
    }
    // An engine that the app runs opens no shell that the agent cannot share: the app's own are its business.
    if (frame.call === 'openTerminal' && !frame.args?.shared) {
      const error = { type: 'invalid_request_error', code: 'invalid_request', message: 'This Nexus host opens only shared terminals.', param: 'shared' }
      return void client.socket.send(JSON.stringify({ id: frame.id, error }))
    }
    const faked = this.git?.answer(frame.call, frame.args ?? {}, (call, args) => this.#ask(call, args))
    if (faked) {
      const asked = frame.id
      return void faked.then(({ then = [], ...answer }) => {
        client.socket.send(JSON.stringify({ ...answer, id: asked }))
        for (const push of then) client.socket.send(JSON.stringify({ sub: (answer.ok as { sub?: number } | undefined)?.sub, ...push }))
      })
    }
    // Gateway takes at most this much of a file in one piece, and the engine's fake takes any amount.
    if (frame.call === 'uploadAttachment' && Buffer.from(String(frame.args?.data), 'base64').length > 512 * 1024) {
      const error = { type: 'invalid_request_error', code: 'invalid_request', message: 'A chunk is base64 of at most 512 KiB.', param: 'data' }
      return void client.socket.send(JSON.stringify({ id: frame.id, error }))
    }
    const asked = frame.args
    const paid = this.plans?.asked(frame) ?? frame
    if (paid.error) return void client.socket.send(JSON.stringify({ id: frame.id, error: paid.error }))
    frame.args = (paid as Frame).args
    const id = this.#next++
    const answered = this.#pictures.asked(frame.call, frame.args ?? {})
    if (answered) this.#uploads.set(id, answered)
    this.#calls.set(id, { client, id: frame.id, call: frame.call, terminal: frame.args?.terminal as string | undefined, session: frame.args?.session as string | undefined, args: asked })
    if (frame.call === 'unwatch') this.#subs.delete(frame.args?.sub as number)
    if (frame.call === 'answerUiRequest') this.#asked.delete(String(frame.args?.request))
    // A file named `slow…` takes its time, so a shot can act while it uploads.
    if (frame.call === 'uploadAttachment' && String(frame.args?.name).startsWith('slow')) return void setTimeout(() => this.#send({ ...frame, id }), 1500)
    const leaves = frame.call === 'deleteSession' ? this.#starts?.leaves(String(frame.args?.session)) : undefined
    if (leaves !== undefined) return void (Number.isFinite(leaves) && setTimeout(() => this.#send({ ...frame, id }), leaves))
    // Long enough to press Stop while nobody knows what came of the start.
    if (this.#starts && frame.call === 'createSession' && /answers late/i.test(String(frame.args?.text))) return void setTimeout(() => this.#send({ ...frame, id }), 6_000)
    if (frame.call === 'watchSessions' && this.listDelay) return void setTimeout(() => this.#send({ ...frame, id }), this.listDelay)
    this.#send({ ...frame, id })
  }
  /** A start that came over REST. */
  async starts({ projectId, prompt, idempotencyKey }: Record<string, string>): Promise<string> {
    const { ok, error } = await this.#ask('createSession', { project: projectId, text: prompt, idempotencyKey })
    if (error) throw new Refused(422, 'idempotency_key_reused', 'This key went with another start.')
    return (ok as { row: { id: string } }).row.id
  }
  /** A real computer archives the project's sessions. The engine's fake leaves them open. */
  async #removeProject(args: Record<string, unknown>): Promise<Frame> {
    const listed = await this.#ask('listSessions', { project: args.project, archived: false })
    const answer = await this.#ask('removeProject', args)
    if (answer.error) return answer
    const { rows = [] } = (listed.ok ?? {}) as { rows?: { id: string }[] }
    for (const { id } of rows) await this.#ask('updateSession', { session: id, archived: true, idempotencyKey: `${String(args.idempotencyKey)}:${id}` })
    return answer
  }

  /** What an agent's call to Nexus's page tool logs, a moment after the message. */
  async #publish(session: string) {
    await new Promise((done) => setTimeout(done, 1_500))
    const id = 'toolu_published'
    await this.agent.emit(session, { kind: 'tool', id, name: 'mcp__nexus__createPage', input: { title: 'Spend dashboard' }, parent: null })
    const output = JSON.stringify({ page: { id: 'pag_art_3', title: 'Spend dashboard' }, version: { version: 1 } })
    await this.agent.emit(session, { kind: 'toolResult', id, output, isError: false, truncated: false, parent: null })
  }

  /** A call of the hub's own. */
  #ask(call: string, args: Record<string, unknown>): Promise<Frame> {
    return new Promise((resolve) => {
      const id = this.#next++
      const client = { socket: { send: (text: string) => resolve(JSON.parse(text) as Frame) } } as unknown as Client
      this.#calls.set(id, { client, id, call, args })
      this.#send({ id, call, args })
    })
  }

  #send(frame: Frame) {
    const text = JSON.stringify(frame)
    this.agent.sent(text)
    if (this.#server?.readyState === WebSocket.OPEN) this.#server.send(text)
  }

  #open(hello: NonNullable<Frame['hello']>) {
    const server = (this.#server = new WebSocket(this.url))
    server.on('open', () => server.send(JSON.stringify({ hello: { ...hello, features: OFFERED } })))
    server.on('message', (data) => this.#to(String(data)))
    server.on('error', () => {})
    server.on('close', (code, reason) => {
      this.#server = this.#hello = undefined
      for (const kept of [this.#calls, this.#subs, this.#early]) kept.clear()
      const known = code >= 1000 && code < 5000 && ![1004, 1005, 1006, 1015].includes(code)
      for (const { socket } of this.#clients) socket.close(known ? code : 1000, reason)
    })
  }

  #welcome(client: Client) {
    client.socket.send(this.#hello!)
    client.up = true
    for (const text of client.early.splice(0)) this.#from(client, text)
    for (const { text, feature } of this.#asked.values()) if (client.features.includes(feature)) client.socket.send(text)
  }

  /** A frame that waited for a slow start. `row`: that session's row is told again. */
  #late(text: string) {
    const frame = JSON.parse(text) as Frame & { payload: { session: string }; all?: string }
    if (frame.event === 'row') {
      const { session } = frame.payload
      return void this.#ask('getSession', { session }).then(({ ok }) => {
        const row = (ok as { row?: object } | undefined)?.row
        for (const sub of this.#lists) this.#subs.get(sub)?.socket.send(JSON.stringify({ event: 'sessionsChanged', sub, payload: { rows: [row] } }))
      })
    }
    if (!frame.all) return this.#to(text)
    for (const [sub, session] of this.#watched) if (session === frame.all) this.#subs.get(sub)?.socket.send(JSON.stringify({ event: frame.event, payload: frame.payload, sub }))
  }
  /** The subscriptions to lists of sessions, and to one session. */
  readonly #lists = new Set<number>()
  readonly #watched = new Map<number, string>()

  #to(given: string) {
    const called = this.#calls.get((JSON.parse(given) as Frame).id ?? -1)
    if (this.#starts && called?.call === 'createSession') {
      const answer = JSON.parse(given) as Frame
      this.#starts.made(answer, String(called.args?.text))
      given = JSON.stringify(answer)
    }
    let raw = this.#starts ? this.#starts.onto(given, called?.call, called?.args) : given
    if (raw === undefined) return
    if (this.#signIns) raw = this.#signIns.onto(raw, called?.call, called?.args)
    if (this.projectsNow && raw.includes('"accountChanged"')) {
      const { payload, ...rest } = JSON.parse(raw) as Frame & { payload: { projects?: Project[] } }
      raw = JSON.stringify({ ...rest, payload: { ...payload, projects: this.projectsNow(payload.projects ?? []) } })
    }
    this.agent.received(raw)
    const read = this.#branching.onto(this.#pictures.onto(this.change(raw)))
    const of = this.#calls.get((JSON.parse(read) as Frame).id ?? -1)
    const frame = this.plans ? this.plans.onto(JSON.parse(read) as Frame, of?.call, of?.args) : (JSON.parse(read) as Frame)
    const text = this.plans ? JSON.stringify(frame) : read
    if (frame.event === 'agentsChanged') for (const { agent, accounts } of (frame.payload as { agents?: { agent: string; accounts?: { state: string }[] }[] }).agents ?? []) if (accounts?.some(({ state }) => state === 'signedIn')) this.#signIns?.agentSignedIn(agent)
    if (frame.id !== undefined && frame.ok) this.#uploads.get(frame.id)?.(frame.ok)
    if (!this.#hello) {
      // A refused hello: the close comes next.
      if (frame.error) return this.#clients.forEach(({ socket }) => socket.send(text))
      const hello = this.lacks.reduce((all, feature) => all.replace(`"${feature}",`, '').replace(`,"${feature}"]`, ']'), text)
      // A newer build of the engine's fake has these two with empty lists. A world has them only when it says so.
      const old = hello.replace(/"(machines|projects)",|,"(machines|projects)"(?=[,\]])/g, '')
      const said = this.lacks.includes('terminalList') ? old : old.replace('"terminals"', '"terminals","terminalList"')
      this.#hello = this.pushed || this.clones ? said.replace('"features":[', `"features":["${this.pushed ? 'machines' : 'projects","cloudClones'}",`) : said
      if (this.plans?.ownKey) this.#hello = this.#hello.replace('"features":[', '"features":["ownKey",')
      if (this.plans?.nexusGoesOn) this.#hello = this.#hello.replace('"features":[', '"features":["nexusGoesOn",')
      for (const feature of this.adds) this.#hello = this.#hello.replace('"features":[', `"features":["${feature}",`)
      this.before.forEach(({ call, args }, at) => void this.#ask(call, { ...args, idempotencyKey: `before:${at}` }))
      return [...this.#clients].forEach((client) => this.#welcome(client))
    }
    if (frame.id !== undefined) {
      const asked = this.#calls.get(frame.id)
      if (!asked) return
      this.#calls.delete(frame.id)
      if (asked.call === 'listProjects' && this.projectsNow && frame.ok) Object.assign(frame.ok, { projects: this.projectsNow((frame.ok as { projects: Project[] }).projects) })
      if (asked.call === 'listProjects' && this.clones && frame.ok) Object.assign(frame.ok, { projects: this.clones.listed((frame.ok as { projects: Project[] }).projects, asked.args?.archived === true) })
      const { sub } = frame.ok ?? {}
      if (sub !== undefined && asked.call.startsWith('watch')) this.#subs.set(sub, asked.client)
      if (sub !== undefined && asked.call === 'watchSessions') this.#lists.add(sub)
      if (sub !== undefined && asked.call === 'watchSession') this.#watched.set(sub, asked.session!)
      if (asked.call === 'deleteSession' && frame.ok) this.#starts?.gone(asked.session!)
      if (sub !== undefined && asked.call === 'watchTerminal') this.git?.watched(asked.terminal!, sub)
      if (sub !== undefined && asked.call === 'watchSession') this.#asks.watched(sub, asked.session!, (push) => asked.client.socket.send(push))
      asked.client.socket.send(JSON.stringify({ ...this.#asks.onto(frame, asked), id: asked.id }))
      for (const early of this.#early.get(sub ?? -1) ?? []) asked.client.socket.send(JSON.stringify(this.#asks.onto(JSON.parse(early) as Frame)))
      this.#early.delete(sub ?? -1)
      return
    }
    if (frame.event === 'uiRequest') {
      const feature = String(frame.payload?.feature)
      this.#asked.set(String(frame.payload?.id), { text, feature })
      return [...this.#clients].filter(({ features }) => features.includes(feature)).at(-1)?.socket.send(text)
    }
    if (frame.sub === undefined) return this.#clients.forEach(({ socket }) => socket.send(text))
    const owner = this.#subs.get(frame.sub)
    if (owner) return owner.socket.send(frame.event === 'sessionLive' ? JSON.stringify(this.#asks.onto(frame)) : text)
    this.#early.set(frame.sub, [...(this.#early.get(frame.sub) ?? []), text])
  }
}
