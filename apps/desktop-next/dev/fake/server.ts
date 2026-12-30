import { type ChildProcess, spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http'
import { readdir, readFile } from 'node:fs/promises'
import { extname, join, normalize } from 'node:path'
import { pathToFileURL } from 'node:url'
import { type WebSocket, WebSocketServer } from 'ws'
import { Agent } from './agent'
import { writeVersion } from './routes/library'
import { Control } from './control'
import { clockOf } from './data'
import { Git } from './git'
import { oldOr } from './old'
import { Hub } from './hub'
import { Clones } from './clones'
import { cloudProjects } from './routes/projects'
import { Notes } from './notes'
import { Pushed } from './pushed'
import { here as orgHere, orgs as orgsOf } from './routes/account'
import { machines } from './routes/cloud'
import { createHash } from 'node:crypto'
import { isEditable, needsIfMatch } from '../../src/shared/etag'
import { mergeOnce } from '../../src/shared/once'
import { Bytes, EventStream, Refused, type Request, type Routes } from './routes'
import { Plans } from './plans'
import { NAMES, start, type World } from './world'
import { hears } from './speech'
import { wordy } from './wordy'

/** Gateway's `KEY_OPTIONAL` (metrics/preconditions.rs), written out again here so that the app's own list is tried against it. */
const KEYLESS = /^\/v1\/(auth\/(device|token|logout)|agents\/check|policies\/test|chat\/completions|presence|threads\/[^/]+\/presence|cloud\/machines\/[^/]+\/activity|sessions\/[^/]+\/runner\/renew|agents\/sessions\/[^/]+\/usage|pages\/[^/]+\/doc)$/

// A whole fake Nexus on one port:
//   /w/<world>@<name>/v1/…       Gateway's REST API (routes/, one file for each domain)
//   /w/<world>@<name>/v1/core    Gateway's core protocol
//   /w/<world>@<name>/engine     the engine of this computer
//   /speech                      the speech service (./speech.ts)
// Each name has a world of its own, so tabs, tests and agents do not disturb each other. The core protocol comes from
// the engine's own fake (crates/nexus-protocol-fake): `npm run get` fetches it, `npm run fake:build` builds it.

/** Words of the core protocol that a server may not have: the app must do without them. */
const NOT_EVERYWHERE = ['startNotes', 'cancelStart', 'terminalList'] as const

const here = import.meta.dirname
const target = process.env.CARGO_TARGET_DIR ?? join(process.env.NEXUS_REPO ?? join(here, '..', '..', '..', '..'), 'target')
const NAME = process.platform === 'win32' ? 'serve.exe' : 'serve'
const fetched = join(here, '..', '..', '.fake', NAME)
const SERVE = process.env.NEXUS_FAKE_SERVE || (existsSync(fetched) ? fetched : join(target, 'debug', 'examples', NAME))

async function load<T>(folder: string): Promise<Map<string, T>> {
  const files = (await readdir(join(here, folder))).filter((file) => file.endsWith('.ts'))
  return new Map(await Promise.all(files.map(async (file) => [file.slice(0, -3), ((await import(pathToFileURL(join(here, folder, file)).href)) as { default: T }).default] as const)))
}

interface Instance {
  world: World
  core: Record<'local' | 'cloud', { url: string; agent: Agent }>
  hubs: Record<'local' | 'cloud', Hub>
  stop(): void
}

/** What the person did before the page opens. An engine that lacks a feature is not asked for it. */
const before = ({ lacks = [], settings = [], mcpServers = [], ownNotes = [] }: World) => [
  ...(lacks.includes('engineSettings') ? [] : settings.map((args) => ({ call: 'updateEngineSettings', args }))),
  ...(lacks.includes('mcpServers') ? [] : mcpServers.map((change) => ({ call: 'changeMcpServer', args: { change } }))),
  ...ownNotes.map((text) => ({ call: 'addNote', args: { text, place: { kind: 'everywhere' } } })),
]

export interface Fake {
  /** `http://127.0.0.1:<port>` */
  origin: string
  /** The base address of a world: `at('default')`. */
  at(world: string, name?: string): string
  /** The agent of this computer's engine, in the world of a base address. */
  agent(base: string): Promise<Agent>
  /** Gateway switches the core protocol on, in the world of a base address that has it off. */
  switchOn(base: string): Promise<void>
  /** The world of a base address, to change in the middle of a check. */
  world(base: string): Promise<World>
  /** Every path of Gateway that was asked for since the last look, also the core protocol's. */
  asked(): string[]
  /** What the engines of a world hold open now. */
  held(base: string): Promise<{ subscriptions: number; clients: number }>
  close(): Promise<void>
}

interface Options {
  port?: number
  /** Goes over every world's own: 0 makes the agent work at once. */
  pace?: number
  /** The folder of a built page (dev/page.ts), to serve at `/`. */
  page?: string
}

export async function startFake({ port = 0, pace, page }: Options = {}): Promise<Fake> {
  if (!existsSync(SERVE)) throw new Error(`The fake of the core protocol is not here: ${SERVE}. \`npm run get\` fetches it.`)
  const [worlds, routes] = await Promise.all([load<World>('worlds'), load<Routes>('routes')])
  const table = mergeOnce<Routes>(routes.values())
  const { process: serve, url } = await startServe()
  const instances = new Map<string, Promise<Instance>>()
  const heard: string[] = []

  const make = async (key: string): Promise<Instance> => {
    const name = key.split('@')[0]!
    const base = worlds.get(name)
    if (!base) throw new Refused(404, 'no_world', `No world "${name}". There are: ${[...worlds.keys()].join(', ')}.`)
    // Each instance may change its own.
    const world = structuredClone(base)
    clockOf(world)
    const controls: Control[] = []
    const one = async (server: 'local' | 'cloud') => {
      const at = `${url}/${encodeURIComponent(`${key}-${server}`)}`
      const control = new Control(`${at}/test`)
      controls.push(control)
      await control.do({ setup: server === 'local' ? withWorkspace(world.local ?? {}) : (world.cloud ?? {}) })
      return { url: at, agent: new Agent(control, pace ?? world.pace ?? 1) }
    }
    const [local, cloud] = await Promise.all([one('local'), one('cloud')])
    for (const { agent } of [local, cloud]) agent.writePage = (page) => writeVersion(world, page)
    // The clock of the engine's fake stands still by itself. `clockOf(world)` is the same time for the rest.
    const clock = setInterval(() => controls.forEach((control) => void control.do({ advance: 200 })), 200)
    const hubs = { local: new Hub(local.url, local.agent, named, new Git(world.remotes ?? {}), world.listDelay, undefined, world.local?.agents && new Plans(world), world.repositories && new Clones(world.repositories, world.downloadRepos), world.branches, world.lacks, before(world), world.filesBack, new Notes(world.noteRepositories ?? {})), cloud: new Hub(cloud.url, cloud.agent, named, new Git(world.remotes ?? {}), world.listDelay, world.pushesMachines ? new Pushed(() => machines(world)) : undefined, world.cloud?.agents && new Plans(world, world.cloud.agents), undefined, world.branches, [...(world.lacks ?? []), ...NOT_EVERYWHERE.filter((one) => !world.cloudCan?.includes(one))], [], undefined, undefined, world.startStep, world.spare === undefined ? undefined : cloudProjects(world), world.keepsWaiting) }
    hubs.cloud.olderMachines = new Set(world.olderMachines)
    hubs.cloud.unread = new Set(world.unread)
    if (world.planAttachments) hubs.cloud.adds = ['planAttachments']
    if (world.directory) {
      hubs.local.adds = ['sessionDirectory']
      hubs.local.directory = world.directory
    }
    if (world.incognito) hubs.local.adds = [...hubs.local.adds, 'incognito']
    if (world.startStep !== undefined) world.startsInCloud = (start) => hubs.cloud.starts(start)
    return {
      world,
      core: { local, cloud },
      hubs,
      stop() {
        clearInterval(clock)
        for (const control of controls) control.close()
      },
    }
  }
  const instance = (key: string) => {
    let made = instances.get(key)
    if (!made) instances.set(key, (made = make(key)))
    return made
  }

  const http = createServer((request, response) => void answer(request, response))
  async function answer(request: IncomingMessage, response: ServerResponse) {
    // As every server: its own time, which is not this computer's.
    let date: { date?: string } = {}
    const send = (status: number, body?: unknown, etag?: string) => {
      response.writeHead(status, { 'access-control-allow-origin': '*', 'access-control-allow-headers': '*', 'access-control-allow-methods': '*', 'access-control-expose-headers': 'etag, date', 'content-type': 'application/json', ...date, ...(etag && { etag }) })
      response.end(body === undefined ? undefined : JSON.stringify(body))
    }
    if (request.method === 'OPTIONS') return send(204)
    try {
      const { pathname, searchParams } = new URL(request.url ?? '/', 'http://fake')
      const [, key, path] = /^\/w\/([^/]+)(\/.*)$/.exec(pathname) ?? []
      if ((!key || !path) && page) return void (await file(page, pathname, response))
      if (!key || !path) return send(200, { worlds: [...worlds.keys()] })
      heard.push(path)
      const { world, hubs } = await instance(decodeURIComponent(key))
      // For a picture: the engine on a session's machine starts again (./hub.ts).
      if (path === '/fake/engine-restart') return (hubs.cloud.restart(searchParams.get('session')!, Number(searchParams.get('ms'))), send(204))
      date = { date: new Date(clockOf(world)).toUTCString() }
      if (world.restDelay) await new Promise((done) => setTimeout(done, world.restDelay! * (0.25 + (createHash('sha256').update(path).digest()[0]! / 255) * 0.75)))
      // As Gateway: once it no longer knows a sign-in, it refuses every call made with it.
      if (world.signedIn === false && request.headers.authorization && !path.startsWith('/v1/auth/')) throw new Refused(401, 'unauthorized', 'Sign in first.')
      // `?world=down`: Gateway answers, and every read behind the sign-in fails.
      if (world.rest?.down && path.startsWith('/v1/') && !/^\/v1\/(auth|tenants\/me|orgs)/.test(path)) throw new Refused(503, 'unavailable', 'Nexus could not be reached.')
      const found = find(table, `${request.method} ${path}`)
      if (!found) throw new Refused(404, 'not_faked', `${request.method} ${path} is not faked. Add it to dev/fake/routes.`)
      const chunks: Buffer[] = []
      for await (const chunk of request) chunks.push(chunk as Buffer)
      const text = Buffer.concat(chunks).toString()
      // A relay of the website asks for the organization of the address: two tabs can be in two.
      const org = orgsOf(world).find(({ slug }) => slug === request.headers['x-fake-org'])
      if (org) orgHere(world).id = org.id
      const asked = { world, query: searchParams, body: request.headers['x-board-filename'] || request.headers['content-type']?.startsWith('image/') ? Buffer.concat(chunks) : text ? JSON.parse(text) : undefined, headers: { ...request.headers, 'x-fake-world': decodeURIComponent(key) } }
      // As Gateway: an editable resource's reads carry an ETag, and its edits demand that ETag back.
      const version = async () => {
        const read = find(table, `GET ${path}`)
        if (!read) return undefined
        const now = await read.run({ ...asked, params: read.params }) ?? {}
        // The themes count their versions, and the count is the ETag.
        if (path === '/v1/theme') return `"${(now as { version: number }).version}"`
        return `"${createHash('sha256').update(JSON.stringify(now)).digest('hex').slice(0, 16)}"`
      }
      // As a Gateway that enforces it (dev does): a POST without a key is refused.
      if (request.method === 'POST' && path.startsWith('/v1/') && !KEYLESS.test(path) && !request.headers['idempotency-key']) throw new Refused(428, 'idempotency_key_required', 'this request changes state: send an Idempotency-Key header')
      if (needsIfMatch(request.method!, path)) {
        const match = request.headers['if-match']
        if (!match) throw new Refused(428, 'if_match_required', 'Send If-Match with the version you read.')
        if (match !== (await version())) throw new Refused(412, 'version_mismatch', 'This changed elsewhere since you opened it. Reload and try again.')
      }
      const answered = await found.run({ ...asked, params: found.params })
      if (answered instanceof Bytes) {
        response.writeHead(200, { 'access-control-allow-origin': '*', 'content-type': answered.type, ...answered.headers })
        return response.end(answered.body)
      }
      if (answered instanceof EventStream) {
        response.writeHead(200, { 'access-control-allow-origin': '*', 'access-control-expose-headers': 'date', 'content-type': 'text/event-stream', 'cache-control': 'no-store', ...date })
        if (typeof answered.text === 'string') return void response.end(answered.text)
        for await (const text of answered.text) {
          // The service goes on when nobody listens any more, and so does this.
          if (!response.destroyed) response.write(text)
        }
        return void response.end()
      }
      send(200, world.rest?.wordy ? wordy(answered ?? {}) : (answered ?? {}), request.method === 'GET' && isEditable(path) ? await version() : undefined)
    } catch (error) {
      const known = error instanceof Refused ? error : new Refused(500, 'fake_broke', String(error))
      if (known.status >= 404) console.error(`fake: ${known.message}`)
      // What is Nexus's own stands beside the message, as on Gateway.
      const { nexus, ...details } = known.details ?? {}
      send(known.status, { error: { code: known.code, message: known.message, ...(nexus !== undefined && { nexus }), ...(Object.keys(details).length > 0 && { details }) } })
    }
  }

  const sockets = new WebSocketServer({ noServer: true })
  http.on('upgrade', (request, socket, head) => {
    const url = new URL(request.url ?? '/', 'http://fake')
    // The speech service is another server: it has an address of its own, that only the token's answer names.
    if (url.pathname === '/speech') return void instance(url.searchParams.get('world') ?? '').then(({ world }) => sockets.handleUpgrade(request, socket, head, (page) => hears(page, url.searchParams, world)), () => socket.destroy())
    const [, key, path] = /^\/w\/([^/]+)\/(v1\/core|engine)$/.exec(url.pathname) ?? []
    if (!key) return socket.destroy()
    if (path !== 'engine') heard.push(`/${path}`)
    const off = () => {
      const body = JSON.stringify({ error: { type: 'server_error', code: 'core_socket_off', message: 'This server does not offer the core protocol.' } })
      socket.end(`HTTP/1.1 503 Service Unavailable\r\ncontent-type: application/json\r\ncontent-length: ${body.length}\r\nconnection: close\r\n\r\n${body}`)
    }
    instance(decodeURIComponent(key)).then(
      ({ hubs, world }) => path !== 'engine' && world.coreOff ? off() : sockets.handleUpgrade(request, socket, head, (page) => (path === 'engine' ? oldOr((one) => hubs.local.join(one), page, world) : refusesOrg(world) ? refuseOrg(page) : hubs.cloud.join(page))),
      () => socket.destroy(),
    )
  })
  await new Promise<void>((resolve, reject) => http.once('error', reject).listen(port, '127.0.0.1', resolve))
  const origin = `http://127.0.0.1:${(http.address() as { port: number }).port}`

  return {
    origin,
    at: (world, name = Math.random().toString(36).slice(2, 8)) => `${origin}/w/${world}@${name}`,
    agent: async (base) => (await instance(decodeURIComponent(base.split('/w/')[1]!))).core.local.agent,
    async held(base) {
      const { hubs } = await instance(decodeURIComponent(base.split('/w/')[1]!))
      return { subscriptions: hubs.local.held.subscriptions + hubs.cloud.held.subscriptions, clients: hubs.local.held.clients + hubs.cloud.held.clients }
    },
    switchOn: async (base) => void ((await instance(decodeURIComponent(base.split('/w/')[1]!))).world.coreOff = false),
    world: async (base) => (await instance(decodeURIComponent(base.split('/w/')[1]!))).world,
    asked: () => heard.splice(0),
    async close() {
      for (const made of instances.values()) await made.then(({ stop }) => stop(), () => {})
      for (const socket of sockets.clients) socket.terminate()
      http.close()
      http.closeAllConnections()
      serve.kill()
    },
  }
}

/** Only the hello's token names the organization, so the socket opens first. */
function refusesOrg(world: World): boolean {
  const { coreOrgs } = world
  if (!coreOrgs || coreOrgs.of.includes(orgHere(world).id)) return false
  if (coreOrgs.opensAfter === undefined) return true
  return coreOrgs.opensAfter-- > 0
}
const refuseOrg = (page: WebSocket) =>
  void page.once('message', () => {
    page.send(JSON.stringify({ error: { type: 'permission_error', code: 'core_socket_off', message: 'This server does not offer the core protocol to your organization.' } }))
    page.close(1008)
  })

const TYPES: Record<string, string> = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.ttf': 'font/ttf', '.wasm': 'application/wasm' }
async function file(folder: string, path: string, response: ServerResponse) {
  const name = path === '/' ? 'index.html' : normalize(path).replace(/^([/\\]|\.\.)+/, '')
  const body = await readFile(join(folder, name)).catch(() => undefined)
  response.writeHead(body ? 200 : 404, {
    'content-type': TYPES[extname(name)] ?? 'application/octet-stream',
    // Their names have a hash.
    ...(name.startsWith('assets') && { 'cache-control': 'max-age=31536000, immutable' }),
  })
  response.end(body)
}

/** A real computer can start a session in its empty workspace in any world, the one folder the engine's fake knows. */
function withWorkspace(setup: NonNullable<World['local']>) {
  const known = (setup.start ?? start([])) as ReturnType<typeof start>
  return { ...setup, start: { ...known, projects: { ...known.projects, pr_folder: { base: 'main' } } } }
}

const named = (frame: string) => (frame.includes('"choices":') ? frame.replace(/"name":"([^"]+)"/g, (_all, name: string) => `"name":${JSON.stringify(NAMES[name] ?? name)}`) : frame)

function find(table: Routes, asked: string) {
  if (table[asked]) return { run: table[asked], params: {} }
  const parts = asked.split('/')
  for (const [route, run] of Object.entries(table)) {
    const wanted = route.split('/')
    if (wanted.length !== parts.length) continue
    const params: Request['params'] = {}
    if (wanted.every((part, i) => (part.startsWith(':') ? ((params[part.slice(1)] = decodeURIComponent(parts[i]!)), true) : part === parts[i]))) return { run, params }
  }
  return undefined
}

/** Port 0 lets the system pick a free one. */
function startServe(): Promise<{ process: ChildProcess; url: string }> {
  const child = spawn(SERVE, ['0'], { stdio: ['ignore', 'pipe', 'inherit'] })
  process.once('exit', () => child.kill())
  return new Promise((resolve, reject) => {
    child.once('error', reject)
    child.once('exit', (code) => reject(new Error(`The fake server ended with ${code}.`)))
    let said = ''
    child.stdout.on('data', (chunk) => {
      const [, port] = /ws:\/\/127\.0\.0\.1:(\d+)/.exec((said += chunk)) ?? []
      if (port) resolve({ process: child, url: `ws://127.0.0.1:${port}` })
    })
  })
}
