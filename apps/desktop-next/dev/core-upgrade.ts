import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { cp, mkdir, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { delimiter, join, resolve } from 'node:path'
import { Worker } from 'node:worker_threads'
import { build } from 'esbuild'
import type { Auth } from '../src/host/auth'
import type { Work } from '../src/host/carry/worker'
import type { SessionPush, WatchItem } from '../src/shared/nexus-kit/protocol/client'
import type { Operations, OperationName, QueuedMessage, SessionLive } from '../src/shared/nexus-kit/protocol/types'
import { fakeEnv } from './env'
import { withoutTitles } from './titles'

// `npm run upgrade:check`: a home that an older engine wrote, opened by the one we ship. No window: the app's own code
// starts both engines, and `steps-agent.mjs` plays Claude Code, so no account and no model is used. Run it before each
// new engine, on each system.
//
//   OLD_HOST=<nexus-host> NEXUS_HOST_BINARY=<nexus-host> npm run upgrade:check [words of the steps to run]
//
// On GitHub's Windows computer the values of the person's MCP servers are in the real Credential Manager. Elsewhere
// they are in a file of the made-up home.

const [before, after] = [process.env.OLD_HOST, process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host'].map((path) => resolve(path ?? ''))
for (const host of [before, after]) if (!existsSync(host!)) throw new Error(`There is no engine at ${host}. Set OLD_HOST and NEXUS_HOST_BINARY.`)
const SECRET = 'made-up-value'
const windows = process.platform === 'win32'

/** Who is signed in. Only then a made-up Gateway answers, and it says whose a token is. */
let person: string | undefined
/** Nobody can reach Gateway, as on a train, or it is down: it answers with an error, or not at all. */
let offline: false | 'gone' | 'error' | 'silent' = false
/** The person signed in once more: another token of theirs. */
let again = ''
const gateway = createServer((request, answer) => {
  if (offline === 'silent') return
  if (offline === 'error') return void answer.writeHead(503).end()
  if (!person || offline) return void request.socket.destroy()
  const [who, org] = (request.headers.authorization ?? '').replace('Bearer made-up-', '').split('-')
  const says: Record<string, unknown> = { '/v1/auth/whoami': { kind: 'person', userId: who }, '/v1/tenants/me': { tenant: { id: `t_${org}`, slug: org } }, '/v1/orgs/settings': { agentSubscriptions: true }, '/v1/models?status=all': { data: [] } }
  const said = says[request.url!]
  answer.writeHead(said ? 200 : 404, { 'content-type': 'application/json' }).end(JSON.stringify(said ?? { error: { code: 'not_found', message: 'No.' } }))
})
await new Promise<void>((done) => gateway.listen(0, '127.0.0.1', done))
gateway.unref()
const GATEWAY = `http://127.0.0.1:${(gateway.address() as AddressInfo).port}`

const { env, home, remove } = await fakeEnv(GATEWAY, async (home) => {
  const bin = join(home, 'bin')
  await mkdir(bin)
  // It also writes down the MCP servers that it gets. The values are made up.
  const agent = join(bin, 'agent.mjs')
  await writeFile(agent, `import { appendFileSync } from 'node:fs'
// A run that keeps no session is no agent of one: the engine has a new session named that way, and gives it the words too.
if (!process.argv.includes('--no-session-persistence')) process.stdin.on('data', (data) => appendFileSync(${JSON.stringify(join(home, 'got.txt'))}, data))
if (process.argv.join(' ').includes('--mcp-config')) appendFileSync(${JSON.stringify(join(home, 'servers.txt'))}, JSON.stringify([process.argv, Object.values(process.env).filter((value) => value.includes(${JSON.stringify(SECRET)}))]) + '\\n')
await import(${JSON.stringify(new URL('steps-agent.mjs', import.meta.url).href)})
`)
  if (windows) await writeFile(join(bin, 'claude.cmd'), `@"${process.execPath}" "${agent}" %*\r\n`)
  else await writeFile(join(bin, 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${agent}' "$@"\n`, { mode: 0o755 })
  return { PATH: `${bin}${delimiter}${process.env.PATH}` }
})
delete env.NEXUS_API_KEY
// Only a computer that is thrown away afterwards.
if (windows && process.env.GITHUB_ACTIONS) env.NEXUS_DESKTOP_KEYCHAIN = 'os'
for (const name of Object.keys(process.env)) if (!(name in env)) delete process.env[name]
Object.assign(process.env, env)

const { LocalService, openService, v1Call, wsTransport } = await import('../src/host/local')
const { dataDir, serviceAddress, servicePaths } = await import('../src/host/paths')
const { Carry } = await import('../src/host/carry')
const { idHere } = await import('../src/host/carry/copy')
const { Client } = await import('../src/shared/nexus-kit/protocol/client')
const { interrupt, keepThenStop } = await import('../src/shared/stop')
const { throughUpdates, waitsWords } = await import('../src/shared/engineUpdate')
const { newIdempotencyKey } = await import('../src/shared/nexus-kit/idempotency-key')
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))
/** The organization the person is in. */
let org: string | undefined
const auth = { engineSignIn: () => (org ? { gateway: GATEWAY, token: person ? `made-up-${person}-${org}${again}` : 'a-made-up-token', org, person: person ?? 'somebody' } : null), get goesWithout() { return !org } } as unknown as Auth

type Transport = ReturnType<typeof wsTransport>
interface Options {
  tooOld?(version: string): boolean
  look?: number
  quiet?: number
  /** What comes before the engine's start: the sessions of the installed app. */
  first?(): Promise<void>
}
/** Nobody waits a minute for a quiet moment here. */
const SOON: Options = { look: 100, quiet: 500 }

class Engine {
  static last: Engine | undefined
  private constructor(
    readonly local: InstanceType<typeof LocalService>,
    readonly client: InstanceType<typeof Client>,
  ) {}
  /** `through`: what lies between the page and the engine. */
  static async start(host: string, { ready = 'ready', through = (one: Transport) => one, heard, first, ...update }: Options & { ready?: string; through?(transport: Transport): Transport; heard?(state: string): void } = SOON) {
    const local = new LocalService(auth, host, { version: '0.0.0', packaged: false }, undefined, update)
    if (first) local.before = first
    const page: { client?: InstanceType<typeof Client> } = {}
    let was = ''
    local.onChange(({ state }) => {
      heard?.(state)
      // As the page does it (models/connection.ts).
      if (state === 'ready' && was !== state) page.client?.reconnect()
      was = state
    })
    await local.start()
    // After a crash the app can meet the old address. The person presses "Try again".
    for (let tries = 0; local.view.state === 'no-service' && tries < 5; tries++) {
      console.log(`  the app says ${local.view.problem?.why}, and tries again`)
      await wait(500)
      await local.start()
    }
    await until('the engine', () => local.view.state === ready, 60_000, () => JSON.stringify(local.view))
    const core = local.core()
    const client = (page.client = new Client({ client: { name: 'upgrade', version: '0' }, tokens: async () => (await core.token()) ?? '' }, through(wsTransport(() => core.open() as never))))
    return (Engine.last = new Engine(local, client))
  }
  static pid = () => (JSON.parse(readFileSync(join(dataDir(), 'run', 'engine.json'), 'utf8')) as { pid: number }).pid
  /** Ends it as a restart of the computer does (`SIGTERM`), or as a crash. */
  async end(signal: 'SIGTERM' | 'SIGKILL' = 'SIGTERM') {
    this.client.close()
    this.local.stop()
    const pid = Engine.pid()
    process.kill(pid, signal)
    await until('its end', () => !alive(pid), 30_000)
  }
  /** The app closes, and its engine goes on. */
  leave() {
    this.client.close()
    this.local.stop()
  }
  call<Name extends OperationName>(name: Name, args: Omit<Operations[Name]['args'], 'idempotencyKey'>) {
    return this.client.call(name, { ...args, idempotencyKey: newIdempotencyKey() } as never) as Promise<Operations[Name]['answer']>
  }
  live = (session: string) =>
    new Promise<SessionLive>((done, fail) => {
      const watch = this.client.watchSession(session, 0, (item: WatchItem<SessionPush>) => {
        if (item.kind === 'ended') fail(new Error(item.error.message))
        else if (item.kind === 'push' && item.push.event === 'sessionLive') {
          watch.end()
          done(item.push.payload)
        }
      })
    })
  async events(session: string) {
    const all = []
    for (let after = 0; ; ) {
      const { events } = await this.client.call('listSessionEvents', { session, after, limit: 500 })
      if (events.length === 0) return all
      all.push(...events)
      after = events.at(-1)!.seq
    }
  }
  /** How often a message of the person's was sent. One that waits is in the log already. */
  async sent(session: string, text: string) {
    if ((await this.queue(session)).some((one) => one.text === text)) return 0
    return JSON.stringify(await this.events(session)).split(`"${text}"`).length - 1
  }
  /** The turns that began, in their order. */
  async began(session: string) {
    return [...new Set((await this.events(session)).flatMap(({ turn, event }) => (event.kind === 'turnStart' && turn ? [turn] : [])))]
  }
  /**
   * As the app does it (`closeTerminal` in models/workbench/terminals.ts). With its last terminal closed nothing holds the
   * older engine, and it may go before it answers. The call then goes to the next one, where the terminal is not.
   */
  closeTerminal = (session: string, terminal: string) =>
    this.call('closeTerminal', { session, terminal }).catch((error: { code?: string }) => {
      if (error.code !== 'terminal_not_found') throw error
    })
  queue = async (session: string) => (await this.live(session)).queue ?? []
  idle = (session: string) => until(`the end of the turn in ${session}`, async () => !(await this.live(session)).turn, 60_000)
  works = (session: string) => until(`a turn in ${session}`, async () => !!(await this.live(session)).turn)
  async open(project: string, text: string) {
    const { row } = await this.call('createSession', { project, text, agent: 'claude', provider: 'subscription:claude:own' })
    return row.id
  }
  later = async (session: string, text: string) => {
    const { turn } = await this.call('sendSessionMessage', { session, text, delivery: 'wait' })
    await until(`${text} in the queue`, async () => (await this.queue(session)).some((one) => one.turn === turn))
    return turn
  }
  change = (session: string, message: string, change: Operations['changeQueuedMessage']['args']['change']) => this.call('changeQueuedMessage', { session, message, change })
  pause = (session: string, message: string) => this.change(session, message, { kind: 'hold', held: true })
}

const alive = (pid: number) => {
  try {
    process.kill(pid, 0)
    return !(process.platform === 'linux' && readFileSync(`/proc/${pid}/stat`, 'utf8').includes(') Z '))
  } catch {
    return false
  }
}
async function until(what: string, look: () => unknown, limit = 30_000, says: () => string = () => '') {
  for (const end = Date.now() + limit; ; await wait(100)) {
    if (await look()) return
    if (Date.now() > end) throw new Error(`${what}: not in ${limit / 1000} s. ${says()}`)
  }
}
const show = (queue: readonly QueuedMessage[]) => queue.map(({ text, held }) => `${text}${held ? ' (paused)' : ''}`)

/** A project in a folder of its own. */
async function bakery(engine: Engine, name: string) {
  const folder = join(home, name)
  await mkdir(folder)
  writeFileSync(join(folder, 'README.md'), `# ${name}\n`)
  const git = (...words: string[]) => execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.com', ...words], { cwd: folder, stdio: 'ignore' })
  git('init', '-b', 'main')
  git('add', '.')
  git('commit', '-m', 'First')
  return (await engine.call('addProject', { folder, picked: true })).project.id
}

// A real turn takes a while. The app holds again what an older engine forgot, and has that long for it.
const [ONE, TWO] = ['one, take 2 seconds', 'two, take 2 seconds']

/** A turn that runs, with two messages behind it and one between them that the person paused. `first` must last until
 *  they are all there: a busy Windows machine needs more than 4 s for that. */
async function line(engine: Engine, project: string, first = 'take 300 seconds') {
  const session = await engine.open(project, first)
  await engine.works(session)
  const one = await engine.later(session, ONE)
  const mine = await engine.later(session, 'mine')
  const two = await engine.later(session, TWO)
  await engine.pause(session, mine)
  return { session, one, mine, two }
}
type Line = Awaited<ReturnType<typeof line>>

/** What the app does when the person presses Resume (models/sessions/stopHold.ts). This engine lets the others follow by itself.
 *  `again`: the app tells it whose hold an engine from before nexus #3014 had not written down (`holdAgain`). */
async function resume(engine: Engine, { session, one, mine }: Line, again = false) {
  if (again) await engine.pause(session, mine)
  await engine.change(session, one, { kind: 'sendNow' })
}

/** One and two are sent once and in order, and the one the person paused only when they say so. */
async function goesOn(engine: Engine, line: Line) {
  const { session, mine } = line
  // Their own ends: between the two is a moment with no turn, and what is sent then goes into the second.
  const over = async () => {
    const ended = (await engine.events(session)).flatMap(({ event }) => (event.kind === 'turnEnd' ? [event.turnId] : []))
    return [line.one, line.two].every((turn) => ended.includes(turn))
  }
  await until('one and two are sent', over).catch(async (error: Error) => {
    throw new Error(`${error.message} It waits: ${show(await engine.queue(session)).join(', ')}`)
  })
  await wait(2_000)
  assert.deepEqual(show(await engine.queue(session)), ['mine (paused)'])
  await engine.change(session, mine, { kind: 'sendNow' })
  await until('mine is sent', async () => (await engine.began(session)).includes(mine))
  await engine.idle(session)
  for (const text of [ONE, TWO, 'mine']) assert.equal(await engine.sent(session, text), 1, `${text} is not there once`)
  assert.deepEqual((await engine.began(session)).filter((turn) => [line.one, line.two, mine].includes(turn)), [line.one, line.two, mine], 'the order')
  assert.deepEqual(await engine.queue(session), [])
}
async function waits(engine: Engine, { session }: Line, ms = 5_000) {
  await wait(ms)
  const queue = await engine.queue(session)
  assert.deepEqual(queue.map(({ text }) => text), [ONE, 'mine', TWO])
  assert.ok(queue.every(({ held }) => held), show(queue).join(', '))
}

const older = /[^\s+]+$/.exec(execFileSync(before!, ['--version'], { encoding: 'utf8' }).trim())![0]
const tooOld = (version: string) => version.includes(older)
/** A shell, as a view of the page has it: one watch, through every connection. */
async function openShell(engine: Engine, session: string) {
  const { terminal } = await engine.call('openTerminal', { session, cols: 80, rows: 24 })
  let text = ''
  const watch = engine.client.watchTerminal(session, terminal.id, 0, (item) => {
    // As the view does it (features/terminal/screens.ts).
    if (item.kind === 'restarted') text = ''
    if (item.kind !== 'push' || !('data' in item.push.payload)) return
    const more = Buffer.from(item.push.payload.data as string, 'base64').toString()
    text += more
    // A shell on Windows asks where the cursor is, and says nothing before a terminal answers.
    if (more.includes('\x1b[6n')) void write('\x1b[1;1R')
  })
  const write = (data: string) => engine.call('writeTerminal', { session, terminal: terminal.id, data: Buffer.from(data).toString('base64') } as never)
  const shown = () => withoutTitles(text)
  /** The words come from the command, and not from what was typed. */
  const says = async (word: string) => {
    const command = windows ? `echo said ^${word}` : `echo said ""${word}`
    await write(`${command}\r`)
    await until(`${word} in the terminal`, () => shown().includes(`said ${word}`), 20_000, () => text)
  }
  /** A program that runs for so long. It is there when it has said something: Windows has no `sleep` of its own. */
  const runs = async (seconds: number) => {
    await write(windows ? `ping -n ${seconds + 1} 127.0.0.1\r` : `sh -c 'echo ru""ns; sleep ${seconds}'\r`)
    await until('the program', () => (windows ? /127\.0\.0\.1:/ : /runs/).test(shown()), 20_000, () => text)
  }
  return { id: terminal.id, text: shown, says, runs, close: () => watch.end() }
}
/** Nothing of these turns was cut. */
async function whole(engine: Engine, session: string, turns: number) {
  const kinds = (await engine.events(session)).map(({ event }) => event.kind)
  assert.equal(kinds.filter((kind) => kind === 'turnEnd').length, turns, kinds.join(' '))
  assert.equal(kinds.filter((kind) => kind === 'turnStart').length, turns, kinds.join(' '))
}

/** Every file in a folder, with what is in it. */
function files(folder: string): Record<string, string> {
  if (!existsSync(folder)) return {}
  return Object.fromEntries(
    readdirSync(folder, { recursive: true, withFileTypes: true })
      .filter((one) => one.isFile())
      .map((one) => join(one.parentPath, one.name))
      .map((path) => [path, createHash('sha256').update(readFileSync(path)).digest('hex')]),
  )
}

/** Windows lets go of an engine's files a moment after its process is over. */
const free = () =>
  until('the files of the engine are free', () => {
    try {
      return !!files(dataDir())
    } catch {
      return false
    }
  })

let count = 0
type Steps = Record<string, () => Promise<void>>
const upgrades: Steps = {
  'an older home opens: sessions, settings and MCP values are as they were': async () => {
    let engine = await Engine.start(before!)
    const project = await bakery(engine, 'older')
    const first = await engine.open(project, 'hello')
    await engine.idle(first)
    await engine.call('updateSession', { session: first, title: 'The first one', pinned: true })
    const second = await engine.open(project, 'long shift 1 of 40')
    await engine.idle(second)
    await engine.call('updateSession', { session: second, archived: true })
    await engine.call('updateEngineSettings', { worktrees: { branchPrefix: 'older/' } })
    await engine.call('changeMcpServer', { change: { kind: 'add', server: { name: 'oven', runs: { kind: 'url', url: 'https://127.0.0.1:9/mcp' }, secrets: [{ name: 'Authorization', value: SECRET }] } } })
    const read = async () => ({
      rows: (await engine.call('listSessions', {})).rows.map(({ id, title, listing, archived, project, agent, createdAt }) => ({ id, title, listing, archived, project, agent, createdAt })).toSorted((a, b) => a.id.localeCompare(b.id)),
      projects: await engine.call('listProjects', {}),
      settings: await engine.call('getEngineSettings', {}),
      servers: await engine.call('listMcpServers', {}),
      first: await engine.events(first),
      second: await engine.events(second),
    })
    const old = await read()
    assert.ok(old.second.length > 40)
    await engine.end()
    engine = await Engine.start(after!)
    const now = await read()
    for (const part of Object.keys(old) as (keyof typeof old)[]) assert.deepEqual(now[part], old[part], part)
    // The agent gets the value, and the old session goes on.
    writeFileSync(join(home, 'servers.txt'), '')
    await engine.call('sendSessionMessage', { session: first, text: 'after the update' })
    await engine.idle(first)
    await until('the agent gets the saved value', () => readFileSync(join(home, 'servers.txt'), 'utf8').includes(SECRET), 5_000)
    if (windows && process.env.GITHUB_ACTIONS) {
      const listed = () => execFileSync('cmdkey', ['/list'], { encoding: 'utf8' }).split('\n').filter((one) => one.includes('desktop-electron.engine')).map((one) => one.trim())
      console.log(`  Credential Manager, agent sandbox off: ${listed().join('; ') || 'nothing'}`)
      await engine.end()
      process.env.NEXUS_DESKTOP_AGENT_SANDBOX = 'on'
      engine = await Engine.start(after!)
      assert.deepEqual(await engine.call('listMcpServers', {}), old.servers)
      console.log(`  Credential Manager, agent sandbox on: ${listed().join('; ') || 'nothing'}`)
      delete process.env.NEXUS_DESKTOP_AGENT_SANDBOX
      await engine.end()
      engine = await Engine.start(after!)
      writeFileSync(join(home, 'servers.txt'), '')
      await engine.idle(await engine.open(project, 'with the sandbox off again'))
      assert.ok(readFileSync(join(home, 'servers.txt'), 'utf8').includes(SECRET), 'the value is lost')
    }
    await engine.end()
  },
  'two people of one organization, before and after the update: each finds their own, and what names nobody shows to both': async () => {
    const rows = async (engine: Engine) => {
      await until('whose the sign-in is', async () => !(await engine.call('listSessions', {})).personUnknown)
      return (await engine.call('listSessions', { limit: 200 })).rows.map(({ id }) => id)
    }
    const as = async (host: string, who: string | undefined, where: string | undefined, then: (engine: Engine) => Promise<void>) => {
      ;[person, org] = [who, where]
      const engine = await Engine.start(host)
      await then(engine)
      await engine.end()
      await free()
    }
    // A home of its own: only the first start of the new engine names the sessions from before.
    process.env.NEXUS_DESKTOP_DATA_DIR = join(home, 'people')
    const made: Record<string, string> = {}
    const open = (name: string) => async (engine: Engine) => {
      const session = (made[name] = await engine.open(await bakery(engine, `people-${name}`), 'hello'))
      await engine.idle(session)
      // The engine asks whose the sign-in is a moment after it.
      await wait(1_500)
    }
    // In one organization there was only Ada. In the other both were, so nobody can say for certain whose each is.
    await as(before!, 'ada', 'mill', open('hers alone'))
    await as(before!, 'ada', 'market', open('ada there'))
    await as(before!, 'bob', 'market', open('bob there'))
    await as(before!, undefined, undefined, open('no account'))
    const shows = async (who: string | undefined, where: string | undefined, names: string[]) =>
      as(after!, who, where, async (engine) => {
        const ids = await rows(engine)
        assert.deepEqual(Object.keys(made).filter((name) => ids.includes(made[name]!)).toSorted(), names.toSorted(), `${who} in ${where}`)
        for (const name of names) assert.ok((await engine.events(made[name]!)).length > 0)
      })
    // What was made with no account belongs to nobody, so it shows to everyone here.
    await shows('ada', 'mill', ['hers alone', 'no account'])
    await shows('bob', 'mill', ['no account'])
    // What a session of before says of its person decides, and with any doubt it stays in both lists: none is lost.
    for (const who of ['ada', 'bob']) await as(after!, who, 'market', async (engine) => {
      const ids = await rows(engine)
      const own = made[`${who} there`]!
      assert.ok(ids.includes(own), `${who} lost a session`)
      assert.ok((await engine.events(own)).length > 0)
      console.log(`  ${who} sees ${['ada there', 'bob there'].filter((name) => ids.includes(made[name]!)).join(' and ')}`)
    })
    await shows(undefined, undefined, ['no account'])
    // What is made from now on names its person.
    await as(after!, 'ada', 'market', open('ada after'))
    await as(after!, 'bob', 'market', async (engine) => {
      await open('bob after')(engine)
      const ids = await rows(engine)
      assert.deepEqual([ids.includes(made['ada after']!), ids.includes(made['bob after']!)], [false, true])
      await assert.rejects(engine.events(made['ada after']!), { code: 'session_not_found' })
    })
    await as(after!, 'ada', 'market', async (engine) => {
      const ids = await rows(engine)
      assert.deepEqual([ids.includes(made['ada after']!), ids.includes(made['bob after']!)], [true, false])
    })
    person = org = undefined
    process.env.NEXUS_DESKTOP_DATA_DIR = join(home, 'nexus')
  },
  'no network: the person sees and opens their sessions, also when the engine starts then, and on its first start after an update': async () => {
    const there = async (what: string, engine: Engine, sessions: string[]) => {
      const { rows, personUnknown } = await engine.call('listSessions', { limit: 200 })
      const open = await Promise.all(sessions.map((id) => engine.events(id).then((all) => all.length > 0, () => false)))
      console.log(`  ${what}: ${rows.filter(({ id }) => sessions.includes(id)).length} of ${sessions.length} listed, ${open.filter(Boolean).length} open${personUnknown ? ', and the engine does not know who it is' : ''}`)
      return rows.filter(({ id }) => sessions.includes(id)).length === sessions.length && open.every(Boolean)
    }
    const wrong: string[] = []
    const note = async (what: string, engine: Engine, sessions: string[]) => void ((await there(what, engine, sessions)) || wrong.push(what))
    ;[person, org] = ['ada', 'mill']
    for (const [from, name] of [[after!, 'the same engine'], [before!, 'the engine before']] as const)
      for (const newer of [false, true]) {
        process.env.NEXUS_DESKTOP_DATA_DIR = join(home, `away-${name.replaceAll(' ', '-')}-${newer}`)
        ;[offline, again] = [false, '']
        let engine = await Engine.start(from)
        const sessions = [await engine.open(await bakery(engine, `away-${from === after}-${newer}`), 'hello')]
        await engine.idle(sessions[0]!)
        await wait(1_500)
        const word = `${name}${newer ? ', signed in again since, and nothing done' : ''}`
        if (newer) {
          again = '-2'
          await engine.local.start()
          await until('the sign-in', () => engine.local.view.state === 'ready')
          await wait(3_000)
        }
        offline = 'gone'
        if (from === after) {
          engine.leave()
          engine = await Engine.start(from)
          await note(`(a) ${word}: the app restarts`, engine, sessions)
        }
        await engine.end()
        await free()
        engine = await Engine.start(after!)
        await note(`${from === after ? '(b)' : '(c)'} ${word}: the engine restarts too`, engine, sessions)
        await engine.end()
        await free()
        for (const how of ['error', 'silent'] as const) {
          offline = how
          const from = Date.now()
          engine = await Engine.start(after!)
          await note(`${word}: Gateway gives ${how === 'error' ? 'an error' : 'no answer'}`, engine, sessions)
          console.log(`    after ${((Date.now() - from) / 1000).toFixed(1)} s`)
          await engine.end()
          await free()
        }
      }
    assert.deepEqual(wrong, [])
  },
  'messages that waited in an older home, after a Stop: none goes by itself, and none is lost': async () => {
    let engine = await Engine.start(before!)
    const kept = await line(engine, await bakery(engine, 'stopped'))
    await keepThenStop(engine.client, kept.session, interrupt(engine.client, kept.session))
    await engine.idle(kept.session)
    await waits(engine, kept)
    await engine.end()
    engine = await Engine.start(after!)
    await waits(engine, kept)
    await resume(engine, kept, true)
    // Held in a turn that runs, it also holds what is behind it, and the row says so.
    await engine.idle(kept.session)
    await wait(3_000)
    assert.equal(await engine.sent(kept.session, ONE), 1)
    assert.equal((await engine.queue(kept.session))[0]?.text, 'mine', 'a message that the person paused was sent')
    assert.equal((await engine.queue(kept.session))[0]?.held, true)
    await engine.change(kept.session, kept.mine, { kind: 'sendNow' })
    await until('the last one is sent', async () => (await engine.sent(kept.session, TWO)) && !(await engine.live(kept.session)).turn)
    for (const text of [ONE, TWO, 'mine']) assert.equal(await engine.sent(kept.session, text), 1, `${text} is not there once`)
    await engine.end()
  },
  'a turn that runs while the engine is replaced goes on, and what waits follows it once': async () => {
    let engine = await Engine.start(before!)
    const session = await engine.open(await bakery(engine, 'running'), 'take 8 seconds')
    await engine.works(session)
    await engine.later(session, 'one')
    await engine.later(session, 'two')
    await engine.end()
    engine = await Engine.start(after!)
    await until('both are sent', async () => (await engine.sent(session, 'two')) && !(await engine.live(session)).turn, 60_000)
    await wait(2_000)
    for (const text of ['one', 'two']) assert.equal(await engine.sent(session, text), 1, `${text} is not there once`)
    assert.deepEqual(await engine.queue(session), [])
    await engine.end()
  },
  'the app is updated, and nothing works: the new engine takes over at the start': async () => {
    let engine = await Engine.start(before!)
    const session = await engine.open(await bakery(engine, 'quiet'), 'hello')
    await engine.idle(session)
    const old = Engine.pid()
    const said = await engine.events(session)
    engine.leave()
    engine = await Engine.start(after!)
    // Windows lets go of its lock a moment before the process is over.
    await until('the end of the older engine', () => !alive(old), 5_000, () => JSON.stringify(engine.local.view))
    assert.deepEqual(await engine.events(session), said)
    await engine.end()
  },
  'the app is updated in a turn: it ends whole on the older engine, and then the new one takes over': async () => {
    let engine = await Engine.start(before!)
    const session = await engine.open(await bakery(engine, 'updated'), 'take 8 seconds')
    await engine.works(session)
    await engine.later(session, 'behind it, take 2 seconds')
    const old = Engine.pid()
    engine.leave()
    engine = await Engine.start(after!)
    assert.ok(alive(old) && (await engine.live(session)).turn, 'the turn was cut')
    assert.deepEqual(engine.local.view.update?.waitsFor.map(({ kind, session }) => [kind, session]), [['turn', session]])
    await until('the new engine', () => !alive(old) && engine.local.view.state === 'ready', 40_000)
    await whole(engine, session, 2)
    assert.equal(engine.local.view.update, undefined)
    await engine.call('sendSessionMessage', { session, text: 'with the new one' })
    await until('its answer', async () => (await engine.events(session)).filter(({ event }) => event.kind === 'turnEnd').length === 3)
    await engine.end()
  },
  'an engine too old for the app, in a turn: the app says what it waits for, and nothing is cut': async () => {
    let engine = await Engine.start(before!)
    const session = await engine.open(await bakery(engine, 'cut'), 'take 6 seconds')
    await engine.works(session)
    const old = Engine.pid()
    engine.leave()
    engine = await Engine.start(after!, { ...SOON, tooOld, ready: 'update-waits' })
    console.log(`  ${waitsWords(engine.local.view.update!)}`)
    assert.ok(alive(old))
    await until('the new engine', () => !alive(old) && engine.local.view.state === 'ready', 40_000)
    await whole(engine, session, 1)
    await engine.end()
  },
  'the person presses Update now in a turn: it goes on with the new engine': async () => {
    let engine = await Engine.start(before!)
    const session = await engine.open(await bakery(engine, 'pressed'), 'take 20 seconds')
    await engine.works(session)
    const old = Engine.pid()
    engine.leave()
    engine = await Engine.start(after!, { ...SOON, tooOld, ready: 'update-waits' })
    // Other parts of the app connect again meanwhile. None of them may start the next engine beside the one that ends.
    const others = setInterval(() => void Promise.resolve(engine.local.core().open()).then((socket) => socket.on('error', () => {}).terminate(), () => {}), 20)
    const from = Date.now()
    await engine.local.updateNow()
    clearInterval(others)
    assert.ok(Date.now() - from < 20_000, 'it waited for a lock that is the new one\'s')
    await until('the new engine', () => !alive(old) && engine.local.view.state === 'ready', 40_000)
    // The new engine asks the agent to go on. Our stand-in then has nothing to do, so its second turn is short.
    await until('it goes on', async () => (await engine.began(session)).length === 2 && !(await engine.live(session)).turn)
    assert.ok(JSON.stringify(await engine.events(session)).includes('"type":"resumed"'))
    assert.equal(await engine.sent(session, 'take 20 seconds'), 1)
    await engine.end()
  },
  'an open terminal, a turn and messages that wait, all at once: the new engine takes over, with nothing lost and nothing twice': async () => {
    let engine = await Engine.start(before!)
    const project = await bakery(engine, 'all')
    const shell = await engine.open(project, 'hello')
    await engine.idle(shell)
    const terminal = await openShell(engine, shell)
    await terminal.says('before-it')
    const session = await engine.open(project, 'take 8 seconds')
    await engine.works(session)
    const next = 'behind it, take 12 seconds'
    await engine.later(session, next)
    const old = Engine.pid()
    engine.leave()
    engine = await Engine.start(after!)
    assert.ok(alive(old), 'the older engine was ended in a turn')
    // Only now: while the person holds one message, the engine lets none of the line go.
    await until('the second turn', async () => (await engine.began(session)).length === 2)
    const mine = await engine.later(session, 'mine')
    await engine.pause(session, mine)
    // Outside Linux an open terminal may be busy, so it holds the update until the person closes it.
    if (process.platform !== 'linux') {
      await engine.idle(session)
      assert.ok(alive(old), 'an open terminal was closed')
      await engine.closeTerminal(shell, terminal.id)
    }
    const now = async () => new Error(`it waits for ${JSON.stringify(engine.local.view.update)}, and in the queue: ${show(await engine.queue(session)).join(', ')}. ${JSON.stringify((await engine.events(session)).map(({ event }) => event)).slice(0, 3_000)}`)
    // One that the person paused beside an open agent counts as work: it holds the update until they send it.
    await engine.idle(session)
    await wait(3_000)
    assert.ok(alive(old))
    assert.deepEqual(show(await engine.queue(session)), ['mine (paused)'])
    await engine.change(session, mine, { kind: 'sendNow' })
    await until('the new engine', () => !alive(old) && engine.local.view.state === 'ready', 30_000).catch(async () => Promise.reject(await now()))
    await wait(2_000)
    await whole(engine, session, 3)
    assert.deepEqual(await engine.queue(session), [])
    for (const text of ['take 8 seconds', next, 'mine']) assert.equal(await engine.sent(session, text), 1, `${text} is not there once`)
    await engine.end()
  },
  'a shell that is there again after an update: its text shows once, and it takes what is typed': async () => {
    const engine = await Engine.start(after!)
    const session = await engine.open(await bakery(engine, 'again'), 'hello')
    await engine.idle(session)
    const shell = await openShell(engine, session)
    await shell.says('before-it')
    // As an app does that comes with a newer engine (src/host/engineUpdate.ts, `#askToStop`).
    const old = Engine.pid()
    const ask = async (call: string, args: Record<string, unknown>) => v1Call(openService(serviceAddress(servicePaths())!), (await engine.local.core().token()) as string, call, args)
    await ask('host_reserve', { for: 'update' })
    // It may be gone before its answer is here. The app takes that as a yes too (src/host/local.ts, `#askToStop`).
    await ask('host_stop', {}).catch((error: Error) => assert.match(error.message, /closed the connection|ECONNRESET|EPIPE/))
    await until('its end', () => !alive(old))
    await engine.local.start()
    await until('the next engine', () => engine.local.view.state === 'ready')
    await until('the shell again', () => shell.text().includes('This is a new shell.'))
    await shell.says('after-it')
    // Every system echoes what is typed, so only the answers are counted.
    for (const once of ['said before-it', 'This is a new shell.', 'said after-it']) assert.equal(shell.text().split(once).length - 1, 1, `${once} is not there once: ${shell.text()}`)
    shell.close()
    await engine.end()
  },
  'a program in one of the person\'s terminals: the older engine stays': async () => {
    let engine = await Engine.start(before!)
    const session = await engine.open(await bakery(engine, 'terminal'), 'hello')
    await engine.idle(session)
    const shell = await openShell(engine, session)
    await shell.says('ready')
    await shell.runs(9)
    const old = Engine.pid()
    const tells = engine.client.hello()?.features?.includes('engineUpdate')
    engine.leave()
    engine = await Engine.start(after!)
    console.log(`  ${waitsWords(engine.local.view.update!)}`)
    await wait(3_000)
    assert.ok(alive(old), 'the program was ended')
    // An engine that says itself what holds it also knows that the program ended. For one from before that, nobody can
    // tell but on Linux, and the open terminal still counts.
    if (process.platform !== 'linux' && !tells) {
      await wait(8_000)
      assert.ok(alive(old), 'an open terminal was closed')
      const open = async () => (await engine.client.call('listTerminals', { session })).terminals.filter(({ state }) => state === 'running')
      console.log(`  open: ${JSON.stringify(await open())}`)
      for (const { id } of await open()) await engine.closeTerminal(session, id)
    }
    await until('the new engine', () => !alive(old) && engine.local.view.state === 'ready', 40_000)
    await engine.end()
  },
  'a program left in another organization: the update waits for it, and nothing says whose it is': async () => {
    const file = join(home, 'nexus', 'run', 'engine.json')
    org = 'bakery'
    let engine = await Engine.start(before!)
    const session = await engine.open(await bakery(engine, 'elsewhere'), 'hello')
    await engine.idle(session)
    // In a shell of their own: a command (`shared`) ends when the engine is signed in to another organization.
    const shell = await openShell(engine, session)
    await shell.says('ready')
    await shell.runs(90)
    shell.close()
    const to = async (next: string) => {
      org = next
      await engine.local.start()
      await until(`the sign-in to ${next}`, () => engine.local.view.state === 'ready')
    }
    await to('library')
    const old = Engine.pid()
    engine.leave()
    engine = await Engine.start(after!)
    await until('what it waits for', () => engine.local.view.update?.waitsFor.length)
    // One engine says `work`, another `terminal`. Neither names a session.
    const [what, ...more] = engine.local.view.update!.waitsFor
    assert.ok(['work', 'terminal'].includes(what!.kind) && !what!.session && !what!.title && !more.length, JSON.stringify(engine.local.view.update))
    console.log(`  ${waitsWords(engine.local.view.update!)}`)
    await wait(3_000)
    assert.ok(alive(old), 'a program in another organization was ended')
    // Back there it can be closed, and then nothing is left.
    await to('bakery')
    const there = (await engine.client.call('listTerminals', { session })).terminals.find(({ id }) => id === shell.id)
    assert.equal(there?.state, 'running')
    await engine.closeTerminal(session, shell.id)
    await until('the new engine', () => !alive(old) && engine.local.view.state === 'ready', 40_000)
    await engine.end()

    // An engine that an app without these notes started: only the press ends it, unless it says itself what holds it.
    engine = await Engine.start(before!)
    const kept = Engine.pid()
    await engine.client.call('ping', {})
    const tells = engine.client.hello()?.features?.includes('engineUpdate')
    engine.leave()
    writeFileSync(file, JSON.stringify({ pid: kept, free: false }))
    engine = await Engine.start(after!)
    if (!tells) {
      await wait(3_000)
      assert.ok(alive(kept), 'it went without a press')
      console.log(`  ${waitsWords(engine.local.view.update!)}`)
      await engine.local.updateNow()
    }
    await until('the new engine', () => !alive(kept) && engine.local.view.state === 'ready', 40_000)
    assert.equal(engine.local.view.update, undefined)
    await engine.end()
    org = undefined
  },
  'a new engine that cannot start: the app says so once, and the next try works': async () => {
    if (windows) return console.log('  not here: the broken program is a shell script')
    let engine = await Engine.start(before!)
    const session = await engine.open(await bakery(engine, 'broken'), 'hello')
    await engine.idle(session)
    engine.leave()
    const broken = join(home, 'broken-program')
    writeFileSync(broken, `#!/bin/sh\n[ "$1" = --version ] && echo 'nexus-host 0.15.3+broken' && exit\necho x >> '${broken}.txt'\nexit 3\n`, { mode: 0o755 })
    const local = new LocalService(auth, broken, { version: '0.0.0', packaged: false }, undefined, SOON)
    await local.start()
    assert.equal(local.view.state, 'no-service')
    assert.equal(local.view.problem?.why, 'stopped')
    await wait(3_000)
    assert.equal(readFileSync(`${broken}.txt`, 'utf8'), 'x\n', 'it was started again and again')
    local.stop()
    engine = await Engine.start(after!)
    await whole(engine, session, 1)
    await engine.end()
  },
  'twelve updates while messages are sent: each arrives once, in its order': async () => {
    const seen = { again: 0, refused: 0 }
    let engine = await Engine.start(before!)
    const project = await bakery(engine, 'stream')
    const session = await engine.open(project, 'hello')
    await engine.idle(session)
    const all: string[] = []
    /** The messages that have an answer, and for each one those that had it when it was sent. */
    const answered: string[] = []
    const follows: [string, string[]][] = []
    /** What became of a message: from the one before it to the end of the log, and what waits now. */
    const tell = async (text: string) => {
      const events = await engine.events(session)
      const at = events.findIndex(({ event }) => event.kind === 'user' && event.text === text)
      const near = events.slice(Math.max(0, at - 12)).filter(({ event }) => !['connection', 'commands', 'usage', 'session'].includes(event.kind))
      console.error(near.map(({ seq, at, turn, event }) => `  ${seq} ${at} ${turn ?? '-'} ${JSON.stringify(event).slice(0, 220)}`).join('\n'))
      console.error(`  it waits: ${JSON.stringify(await engine.queue(session))}`)
    }
    for (let round = 1; round <= 12; round++) {
      // A turn keeps the older engine until the new app is open.
      const { turn } = await engine.call('sendSessionMessage', { session, text: `round ${round}, take 1 seconds` })
      assert.ok(turn)
      const old = Engine.pid()
      engine.leave()
      const sent = new Map<string, number>()
      let cut = () => {}
      let atOnce: (() => void) | undefined
      engine = await Engine.start(after!, {
        look: 20,
        quiet: 0,
        // The host closes the page's connection at this moment (src/host/index.ts). One message is on its way then.
        heard: (state) => {
          if (state !== 'starting' || !atOnce) return
          atOnce()
          setTimeout(cut, Math.random() * 3)
        },
        through: (one) => ({
          open: (events) => {
            const made = one.open(events)
            cut = () => (made.close(), events.closed(4001))
            return {
              ...made,
              send: (text) => {
                const key = /"idempotencyKey":"([^"]+)"/.exec(text)?.[1]
                if (key) sent.set(key, (sent.get(key) ?? 0) + 1)
                made.send(text)
              },
              close: () => made.close(),
            }
          },
        }),
      })
      const app = engine
      // As the page sends (models/change.ts).
      const changes = throughUpdates((then) => {
        let was: string | undefined
        return app.client.statusChanges(({ kind }) => {
          if (kind === 'up' && was && was !== 'up') then()
          was = kind
        })
      })
      const answers: Promise<unknown>[] = []
      /** Each message by its turn. */
      const turns = new Map<string, string>()
      const what = () => `round ${round}: ${JSON.stringify(app.local.view)}`
      const say = () => {
        const text = `m${String(all.length).padStart(3, '0')}.`
        all.push(text)
        // Those on their way together can pass each other: one that was refused goes again after one that lost its
        // connection. In the app a message waits for the answer of the one before it (models/sessions/outbox.ts).
        const before = [...answered]
        follows.push([text, before])
        const key = newIdempotencyKey()
        answers.push(
          changes(() =>
            app.client.call('sendSessionMessage', { session, text, delivery: 'wait', idempotencyKey: key }).catch((error) => {
              seen.refused++
              throw error
            }),
          ).then((done) => {
            answered.push(text)
            turns.set(done.turn, text)
          }),
        )
      }
      atOnce = say
      while (alive(old) || app.local.view.state !== 'ready') {
        for (let some = Math.ceil(Math.random() * 3); some; some--) say()
        // The engine can go only between two turns.
        if (app.local.view.state === 'ready') await app.idle(session).catch(() => {})
        await wait(Math.random() * 400)
        assert.ok(answers.length < 300, `no update came, ${what()}`)
      }
      atOnce = undefined
      say()
      await Promise.all(answers)
      seen.again += [...sent.values()].filter((times) => times > 1).length
      // What is shown does not tell: between two turns is a moment with no turn and nothing that waits, though the next
      // message is on its way. An engine that is ended there keeps that message for the person.
      const open = async () => {
        for (const { event } of await engine.events(session)) if (event.kind === 'turnEnd') turns.delete(event.turnId as string)
        return [...turns.values()]
      }
      // Many turns wait here, one after the other, and a slow computer needs its time for each: the limit is for the next one.
      for (let left = (await open()).length; left; left = turns.size)
        await until('the next turn', async () => (await open()).length < left).catch(async (error: Error) => {
          await tell([...turns.values()][0]!)
          throw new Error(`${error.message} No end of the turn of ${[...turns.values()].join(' ')}`)
        })
      // Back to the older one, for the next round.
      await engine.end()
      if (round < 12) engine = await Engine.start(before!)
    }
    engine = await Engine.start(after!)
    const log = (await engine.events(session)).flatMap(({ event }) => (event.kind === 'user' && typeof event.text === 'string' && /^m\d+\.$/.test(event.text) ? [event.text] : []))
    assert.deepEqual(log.toSorted(), all, 'a message is lost or there twice')
    const got = readFileSync(join(home, 'got.txt'), 'utf8')
    for (const text of all) {
      const times = got.split(text).length - 1
      if (times === 1) continue
      await tell(text)
      assert.fail(`the agent got ${text} ${times} times`)
    }
    // Here no engine is ended before its work. A message that the engine held for the person was left behind by an update.
    const left = (await engine.events(session)).flatMap(({ event }) => (event.kind === 'queueNoticeHold' && event.held ? [event.seq] : []))
    assert.deepEqual(left, [], 'an update left messages to the person')
    for (const [text, before] of follows) for (const one of before) assert.ok(log.indexOf(one) < log.indexOf(text), `${text} was sent after the answer to ${one}, and came before it`)
    assert.ok(seen.again >= 10, `only ${seen.again} were on their way`)
    console.log(`  ${all.length} messages, ${seen.again} sent again after the connection dropped, ${seen.refused} refused while the engine made way`)
    await engine.end()
  },
}

// These steps create their own sessions on the current engine. They need neither an old store nor its MCP values.
const restarts: Steps = {
  'Stop, as the app does it: nothing goes by itself, and Resume leaves what the person paused': async () => {
    const engine = await Engine.start(after!)
    const project = await bakery(engine, `stop-${++count}`)
    for (let round = 1; round <= 8; round++) {
      const kept = await line(engine, project)
      // Every other time it is "Restart the agent", which stops the turn too.
      await keepThenStop(engine.client, kept.session, round % 2 ? interrupt(engine.client, kept.session) : () => engine.call('stopSession', { session: kept.session, restart: true }))
      await engine.idle(kept.session)
      await waits(engine, kept, 1_500)
      await resume(engine, kept)
      await goesOn(engine, kept).catch((error: Error) => {
        throw new Error(`round ${round} of 8: ${error.message}`)
      })
    }
    await engine.end()
  },
  'Stop, and then a new message: it goes first, and what waited follows': async () => {
    const engine = await Engine.start(after!)
    const project = await bakery(engine, `new-${++count}`)
    const kept = await line(engine, project)
    await keepThenStop(engine.client, kept.session, interrupt(engine.client, kept.session))
    await engine.idle(kept.session)
    const { turn } = await engine.call('sendSessionMessage', { session: kept.session, text: 'new' })
    await goesOn(engine, kept)
    const began = await engine.began(kept.session)
    assert.ok(began.indexOf(turn) < began.indexOf(kept.one), 'the new one is not first')
    await engine.end()
  },
  'the engine says who paused what, and an edit of a waiting message (features/session/queuedEdit.ts) keeps it so': async () => {
    const engine = await Engine.start(after!)
    const kept = await line(engine, await bakery(engine, `edit-${++count}`))
    const { session, one, two, mine } = kept
    const holders = async () => (await engine.queue(session)).map(({ turn, heldBy }) => [turn, heldBy ?? null])
    // New words end a pause, so the app pauses it again.
    await engine.change(session, mine, { kind: 'edit', text: 'mine' })
    await engine.pause(session, mine)
    await keepThenStop(engine.client, session, interrupt(engine.client, session))
    await engine.idle(session)
    assert.deepEqual(await holders(), [[one, 'engine'], [mine, 'person'], [two, 'engine']])
    // One that the engine keeps is changed: while the person types it does not go with the others.
    await engine.pause(session, two)
    await engine.change(session, one, { kind: 'sendNow' })
    await until('one is answered', async () => (await engine.sent(session, ONE)) && !(await engine.live(session)).turn)
    await wait(1_000)
    assert.deepEqual(await holders(), [[mine, 'person'], [two, 'person']], 'a message went from under the person')
    // What the agent itself got: the log also has the edit.
    const got = (text: string) => readFileSync(join(home, 'got.txt'), 'utf8').split(text).length - 1
    const old = got(TWO)
    await engine.change(session, two, { kind: 'edit', text: 'two in new words, take 2 seconds' })
    await engine.change(session, two, { kind: 'hold', held: false }).catch(() => {})
    await until('two is answered', async () => (await engine.began(session)).includes(two) && !(await engine.live(session)).turn)
    assert.deepEqual(await holders(), [[mine, 'person']])
    assert.equal(await engine.sent(session, ONE), 1, 'one is not there once')
    assert.deepEqual([got('two in new words'), got(TWO)], [1, old], 'the agent got the new words not once, or the old ones')
    await engine.end()
  },
  'the engine is killed and the app opened at once, 20 times: a new engine, and no error': async () => {
    const heard: string[] = []
    let engine = await Engine.start(after!)
    const session = await engine.open(await bakery(engine, 'killed'), 'hello')
    await engine.idle(session)
    const took: number[] = []
    for (let time = 0; time < 20; time++) {
      const old = Engine.pid()
      engine.leave()
      process.kill(old, 'SIGKILL')
      const from = Date.now()
      engine = await Engine.start(after!, { ...SOON, heard: (state) => heard.push(state) })
      await engine.live(session)
      took.push(Date.now() - from)
      assert.ok(Engine.pid() !== old && alive(Engine.pid()), 'no new engine')
    }
    console.log(`  back in ${Math.min(...took)} to ${Math.max(...took)} ms`)
    assert.deepEqual(heard.filter((state) => !['starting', 'ready'].includes(state)), [])
    await engine.end()
  },
  'an engine on its way out still has the lock: the app waits for it, and starts one': async () => {
    const address = servicePaths()[windows ? 'port' : 'socket']
    for (const [ms, says] of [[200, true], [200, false], [4_000, false]] as const) {
      let engine = await Engine.start(after!)
      const old = Engine.pid()
      engine.leave()
      // `says`: its address is still there. Else it no longer says where it listens.
      if (!says) rmSync(address)
      const heard: string[] = []
      const starts = Engine.start(after!, { ...SOON, heard: (state) => heard.push(state) })
      await wait(ms)
      process.kill(old, 'SIGKILL')
      engine = await starts
      await until('the new engine', () => engine.local.view.state === 'ready' && Engine.pid() !== old && alive(Engine.pid()))
      assert.deepEqual(heard.filter((state) => !['starting', 'ready', ...(says ? ['offline'] : [])].includes(state)), [], `${ms} ms`)
      await engine.end()
    }
    // One that hangs is never ended, and nothing runs beside it.
    const engine = await Engine.start(after!)
    const old = Engine.pid()
    engine.leave()
    rmSync(address)
    const local = new LocalService(auth, after!, { version: '0.0.0', packaged: false }, 6_000, SOON)
    await local.start()
    assert.deepEqual([local.view.state, local.view.problem?.why, alive(old), Engine.pid()], ['no-service', 'already-running', true, old])
    local.stop()
    await engine.end('SIGKILL')
  },
  'two apps start at once: one engine': async () => {
    const heard: string[] = []
    const hears = { ...SOON, heard: (state: string) => heard.push(state) }
    const [one, two] = await Promise.all([Engine.start(after!, hears), Engine.start(after!, hears)])
    assert.ok(!heard.includes('no-service'), `an error was shown: ${JSON.stringify([heard, one.local.view, two.local.view])}`)
    // On Windows the note can name the one that lost, until it has ended.
    if (windows) await wait(1_500)
    const pid = Engine.pid()
    await wait(1_500)
    assert.equal(Engine.pid(), pid)
    assert.ok(alive(pid))
    assert.deepEqual([one.local.view.state, two.local.view.state], ['ready', 'ready'])
    // Both talk to the same one.
    await bakery(one, 'shared')
    assert.ok(JSON.stringify((await two.client.call('listProjects', {})).projects).includes('shared'))
    two.leave()

    // The second one comes when the engine of the first answers and has no note yet: it leaves it alone.
    const file = join(dataDir(), 'run', 'engine.json')
    const note = readFileSync(file)
    rmSync(file)
    const third = Engine.start(after!, hears)
    await wait(300)
    writeFileSync(file, note)
    const late = await third
    assert.deepEqual([Engine.pid(), alive(pid)], [pid, true], 'it ended an engine that another app had just started')
    late.leave()

    // The note never comes, so the engine makes way. The first app starts the next one before the lock was ever seen free.
    // Not on Windows: it does not say whose the lock is, so nobody can end an engine with no note.
    if (windows) return one.end()
    rmSync(file)
    let opens = true
    const atOnce = (async () => {
      for (; opens; await wait(5)) await Promise.resolve(one.local.core().open()).then((socket) => socket.on('error', () => {}).terminate(), () => {})
    })()
    const said: string[] = []
    const last = await Engine.start(after!, { ...SOON, heard: (state) => said.push(state) })
    opens = false
    await atOnce
    assert.ok(!alive(pid))
    assert.deepEqual(said.filter((state) => state !== 'starting' && state !== 'ready'), [], `an error was shown: ${JSON.stringify(said)}`)
    last.leave()
    await one.end()
  },
  'a turn that fails: nothing goes by itself': async () => {
    const engine = await Engine.start(after!)
    const kept = await line(engine, await bakery(engine, 'failed'), 'take 20 seconds and fail now')
    await engine.idle(kept.session)
    await waits(engine, kept)
    await resume(engine, kept)
    await goesOn(engine, kept)
    await engine.end()
  },
  'a crash and a restart of the engine: the paused one stays, the others go once': async () => {
    for (const signal of ['SIGKILL', 'SIGTERM'] as const) {
      let engine = await Engine.start(after!)
      const kept = await line(engine, await bakery(engine, signal.toLowerCase()), 'take 20 seconds')
      await engine.end(signal)
      engine = await Engine.start(after!)
      await goesOn(engine, kept).catch((error: Error) => {
        throw new Error(`${signal}: ${error.message}`)
      })
      await engine.end()
    }
  },
}

const policy: Steps = {
  'the administrator allows no sessions here any more: an engine from before ends its work, and waits for nobody': async () => {
    for (const host of [before!, after!]) {
      const name = host === before ? 'policy-older' : 'policy-new'
      /** `leaves`: what is under way when the app closes. Back come the engine and how long it took to end. */
      const ends = async (what: string, leaves: (engine: Engine, project: string) => Promise<string>, meanwhile = async (_old: number) => {}, unsure = 3_000) => {
        let engine = await Engine.start(host)
        const session = await leaves(engine, await bakery(engine, `${name}-${what}`))
        const old = Engine.pid()
        engine.leave()
        const local = new LocalService(auth, after!, { version: '0.0.0', packaged: false, allowed: Promise.resolve(false) }, undefined, { ...SOON, unsure })
        const from = Date.now()
        await local.start()
        await meanwhile(old)
        await until(`${what}: the end of the engine`, () => !alive(old), 40_000)
        console.log(`  ${name}, ${what}: gone after ${((Date.now() - from) / 1_000).toFixed(1)} s`)
        assert.equal(local.view.state, 'not-allowed')
        local.stop()
        await free()
        engine = await Engine.start(after!)
        return { engine, session }
      }
      const answers = () => (existsSync(join(home, 'answered.txt')) ? readFileSync(join(home, 'answered.txt'), 'utf8') : '')

      const asks = await ends('question', async (engine, project) => {
        const session = await engine.open(project, 'ask first')
        await until('the question', async () => ((await engine.live(session)).prompts ?? []).length === 1)
        return session
      })
      const kinds = (await asks.engine.events(asks.session)).map(({ event }) => JSON.stringify(event))
      console.log(`  the question then: ${kinds.filter((one) => /pproval|rompt|otice/.test(one)).join(' ').slice(0, 700)}`)
      assert.ok(!answers().includes('allow'), 'the question was approved')
      assert.ok(!kinds.some((one) => /"(allow|allowed|approved)"/.test(one)), 'the question counts as approved')
      await asks.engine.end()

      const waits = await ends('paused message', async (engine, project) => {
        const session = await engine.open(project, 'take 3 seconds')
        await engine.works(session)
        await engine.pause(session, await engine.later(session, 'mine'))
        await engine.idle(session)
        return session
      })
      await wait(3_000)
      assert.deepEqual(show(await waits.engine.queue(waits.session)), ['mine (paused)'])
      assert.equal(await waits.engine.sent(waits.session, 'mine'), 0)
      await waits.engine.change(waits.session, (await waits.engine.queue(waits.session))[0]!.turn, { kind: 'sendNow' })
      await until('mine is sent', async () => (await waits.engine.sent(waits.session, 'mine')) === 1)
      await waits.engine.idle(waits.session)
      await waits.engine.end()

      const shell = await ends('idle terminal', async (engine, project) => {
        const session = await engine.open(project, 'hello')
        await engine.idle(session)
        const terminal = await openShell(engine, session)
        await terminal.says('idle')
        terminal.close()
        return session
      })
      await shell.engine.end()

      // What ends by itself does so.
      const turn = await ends('turn', async (engine, project) => {
        const session = await engine.open(project, 'take 8 seconds')
        await engine.works(session)
        return session
      })
      await whole(turn.engine, turn.session, 1)
      await turn.engine.end()
      // A program in a terminal, where the engine can tell.
      if (process.platform !== 'linux') continue
      const program = await ends('program in a terminal', async (engine, project) => {
        const session = await engine.open(project, 'hello')
        await engine.idle(session)
        const { terminal } = await engine.call('openTerminal', { session, cols: 80, rows: 24 })
        await engine.call('writeTerminal', { session, terminal: terminal.id, data: Buffer.from('sleep 9\r').toString('base64') } as never)
        await wait(1_000)
        return session
      }, async (old) => {
        await wait(5_000)
        assert.ok(alive(old), 'the program was ended')
      })
      await program.engine.end()
    }
  },
  'the administrator allows no sessions here: no engine, no copy, and nothing is deleted': async () => {
    const worker = await build({ entryPoints: [resolve('src/host/carry/worker.ts')], bundle: true, format: 'esm', platform: 'node', write: false })
    const begin = (work: Work) => new Worker(new URL(`data:text/javascript,${encodeURIComponent(worker.outputFiles[0]!.text)}`), { workerData: work })
    const installed = join(home, 'installed')
    /** As the host puts it together (src/host/index.ts). */
    const carry = () => new Carry(installed, dataDir(), () => undefined, () => {}, begin).before
    const notAllowed = async () => {
      const local = new LocalService(auth, after!, { version: '0.0.0', packaged: false, allowed: Promise.resolve(false) }, undefined, SOON)
      local.before = carry()
      const heard = new Set<string>()
      local.onChange(({ state }) => void heard.add(state))
      await local.start()
      return { local, heard }
    }

    let engine = await Engine.start(after!)
    const session = await engine.open(await bakery(engine, 'policy'), 'bread for the policy')
    await engine.idle(session)
    await engine.end()
    await free()
    await cp(join(home, 'nexus'), installed, { recursive: true, filter: (path) => statSync(path).isDirectory() || statSync(path).isFile() })
    const theirs = files(installed)
    assert.ok(theirs[join(installed, 'workbench.sqlite3')], 'there is no store to copy')

    // An engine from before the policy goes once it has nothing to do.
    engine = await Engine.start(after!)
    const old = Engine.pid()
    engine.leave()
    const one = await notAllowed()
    await until('the engine from before ends', () => !alive(old), 60_000)
    one.local.stop()
    await free()

    // The home as it was then, and a new computer. The person also tries again.
    const kept = files(join(home, 'nexus'))
    for (const place of [join(home, 'nexus'), join(home, 'new computer')]) {
      process.env.NEXUS_DESKTOP_DATA_DIR = place
      try {
        const { local, heard } = await notAllowed()
        await local.start()
        await wait(3_000)
        assert.equal(local.view.state, 'not-allowed')
        assert.deepEqual([...heard].filter((state) => state !== 'not-allowed'), [], 'it began something')
        assert.equal(await local.core().token(), null)
        local.stop()
      } finally {
        process.env.NEXUS_DESKTOP_DATA_DIR = join(home, 'nexus')
      }
    }
    assert.equal(existsSync(join(home, 'new computer')), false, 'something was made on the new computer')
    assert.deepEqual(files(join(home, 'nexus')), kept)
    assert.deepEqual(files(installed), theirs)

    // Without the policy it is all there, with the copy that the steps before would have seen.
    engine = await Engine.start(after!, { ...SOON, first: carry() })
    assert.ok((await engine.events(session)).length > 0)
    await until('the copy', async () => (await engine.call('listSessions', {})).rows.some(({ id }) => id === idHere(session)))
    await engine.end()
    // To read the store, SQLite puts two files of its own beside it (src/host/carry/copy.ts).
    assert.deepEqual(Object.fromEntries(Object.entries(files(installed)).filter(([path]) => !/sqlite3-(shm|wal)$/.test(path))), Object.fromEntries(Object.entries(theirs).filter(([path]) => !/sqlite3-(shm|wal)$/.test(path))))
  },
}

// A step that fails closes the connection under what is still on its way. That is not the error to show.
process.on('unhandledRejection', (error) => console.error(`  ${String(error)}`))
// CI runs the two parts in separate processes. Each gets its own home, Gateway and engine lock.
const chosen = process.argv.slice(2)
const part = chosen[0]?.startsWith('--') ? chosen.shift() : undefined
if (part && part !== '--upgrades' && part !== '--restarts') throw new Error(`Unknown part: ${part}`)
const steps = part === '--upgrades' ? { ...upgrades, ...policy } : part === '--restarts' ? restarts : { ...upgrades, ...restarts, ...policy }
let failed = 0
for (const [name, step] of Object.entries(steps)) {
  if (chosen.length && !chosen.some((words) => name.includes(words))) continue
  // Where a step that failed left it is not where the next one begins.
  org = person = undefined
  offline = false
  again = ''
  process.env.NEXUS_DESKTOP_DATA_DIR = join(home, 'nexus')
  try {
    await step()
    console.log(`✓ ${name}`)
  } catch (error) {
    failed++
    console.error(`✗ ${name}\n${(error as Error).stack}`)
    await Engine.last?.end('SIGKILL').catch(() => {})
  }
}
if (failed && existsSync(join(home, 'nexus', 'service.log'))) console.error(readFileSync(join(home, 'nexus', 'service.log'), 'utf8').slice(-3_000))
await remove().catch(() => {})
process.exit(failed ? 1 : 0)
