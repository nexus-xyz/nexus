import { strict as assert } from 'node:assert'
import { execFileSync, spawn } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, openSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { mkdir, writeFile } from 'node:fs/promises'
import { delimiter, join, resolve } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { Worker } from 'node:worker_threads'
import { build } from 'esbuild'
import WebSocket from 'ws'
import type { Auth } from '../src/host/auth'
import type { Work } from '../src/host/carry/worker'
import type { SessionPush, WatchItem } from '../src/shared/nexus-kit/protocol/client'
import type { OperationName, Operations, SessionLive } from '../src/shared/nexus-kit/protocol/types'
import { fakeEnv } from './env'
import { startFake } from './fake/server'

// Two real engines in one made-up home, for the checks of src/host/carry: one as the installed app runs it, one as this
// app does. `steps-agent.mjs` plays Claude Code: no account, no model, no window. OLD_HOST is the installed app's engine;
// without it both are NEXUS_HOST_BINARY.

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
export const oldHost = process.env.OLD_HOST ? resolve(process.env.OLD_HOST) : host
// The organization is asked whether it allows personal plans.
const fake = await startFake()
export const GATEWAY = fake.at('empty')
export const { env, home, remove } = await fakeEnv(GATEWAY, async (home) => {
  const bin = join(home, 'bin')
  await mkdir(bin)
  // It writes down how it was started for a session, not when the engine only asks for the plan's usage, and what it was told.
  await writeFile(join(bin, 'agent.mjs'), `import { appendFileSync } from 'node:fs'
if (process.argv.includes('--output-format') && !process.argv.includes('--no-session-persistence')) appendFileSync(${JSON.stringify(join(home, 'started.txt'))}, JSON.stringify({ args: process.argv.slice(2), cwd: process.cwd() }) + '\\n')
// It works on files when it is told to, before it answers.
process.stdin.on('data', (data) => {
  if (!String(data).includes('change a file')) return
  appendFileSync('README.md', 'by the agent\\n')
  appendFileSync('by-the-agent.txt', 'new\\n')
})
await import(${JSON.stringify(new URL('steps-agent.mjs', import.meta.url).href)})
process.stdin.on('data', (data) => appendFileSync(${JSON.stringify(join(home, 'got.txt'))}, data))
`)
  await writeFile(join(bin, 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${join(bin, 'agent.mjs')}' "$@"\n`, { mode: 0o755 })
  return { PATH: `${bin}${delimiter}${process.env.PATH}` }
})
delete env.NEXUS_API_KEY
export const other = join(env.XDG_DATA_HOME!, 'xyz.nexus.desktop')
env.NEXUS_CARRY_FROM = other
for (const name of Object.keys(process.env)) if (!(name in env)) delete process.env[name]
Object.assign(process.env, env)

const { engineEnv, LocalService, wsTransport } = await import('../src/host/local')
export const { dataDir, installedDataDir } = await import('../src/host/paths')
export const { searchMessages } = await import('../src/host/folder')
const { Carry } = await import('../src/host/carry')
const { Client } = await import('../src/shared/nexus-kit/protocol/client')
const { newIdempotencyKey } = await import('../src/shared/nexus-kit/idempotency-key')
export const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))
export async function until(what: string, look: () => unknown, limit = 30_000, says: () => string = () => '') {
  for (const end = Date.now() + limit; ; await wait(50)) {
    if (await look()) return
    if (Date.now() > end) throw new Error(`${what}: not in ${limit / 1000} s. ${says()}`)
  }
}
export const signIn = { gateway: GATEWAY, token: 'a-made-up-token', org: 'org_acme' }

/** As the app starts it: the built worker, from its text. */
const worker = await build({ entryPoints: [resolve('src/host/carry/worker.ts')], bundle: true, format: 'esm', platform: 'node', write: false })
export const begin = (work: Work) => new Worker(new URL(`data:text/javascript,${encodeURIComponent(worker.outputFiles[0]!.text)}`), { workerData: work })

type CoreClient = InstanceType<typeof Client>
export class Engine {
  static open = new Set<Engine>()
  constructor(
    readonly client: CoreClient,
    readonly end: () => Promise<void>,
    /** This app's own service. */
    readonly local?: InstanceType<typeof LocalService>,
  ) {
    Engine.open.add(this)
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
  async rows() {
    const all = []
    for (let cursor: string | undefined; ; ) {
      const page = (await this.call('listSessions', { ...(cursor && { cursor }) } as never)) as Operations['listSessions']['answer'] & { next?: string | null }
      all.push(...page.rows)
      cursor = page.next ?? undefined
      if (!cursor) return all
    }
  }
  named = async (title: string) => (await this.rows()).filter((row) => row.title === title)
  one = async (title: string) => {
    const found = await this.named(title)
    assert.equal(found.length, 1, `${title} is there ${found.length} times`)
    return found[0]!
  }
  /** The turns that ended. */
  ended = async (session: string) => (await this.events(session)).filter(({ event }) => event.kind === 'turnEnd').length
  /** No turn goes on, and at least so many ended: one that was just asked for has not begun yet. */
  idle = (session: string, turns = 1) => until(`the end of turn ${turns} in ${session}`, async () => (await this.ended(session)) >= turns && !(await this.live(session)).turn, 60_000)
  async start(project: string, text: string, title: string, more: Partial<Operations['createSession']['args']> = {}) {
    const { row } = await this.call('createSession', { project, text, agent: 'claude', provider: 'subscription:claude:own', worktree: false, ...more })
    await this.call('updateSession', { session: row.id, title })
    return row.id
  }
  async say(session: string, text: string) {
    const before = await this.ended(session)
    await this.call('sendSessionMessage', { session, text })
    await this.idle(session, before + 1)
  }
}

/** The engine as the installed app has it: in that app's own home. */
export async function installed(): Promise<Engine> {
  mkdirSync(other, { recursive: true, mode: 0o700 })
  const sockets = mkdtempSync('/tmp/ne-')
  const socket = join(sockets, 's')
  const args = ['local', '--data', other, '--socket', socket, '--worktrees', join(home, 'nexus-worktrees'), '--reviews', join(home, 'nexus-reviews'), '--idle-exit', '600', '--app-program', oldHost]
  const log = openSync(join(home, 'other.log'), 'a')
  const child = spawn(oldHost, args, { stdio: ['ignore', log, log], env: engineEnv(process.env, true) })
  await until('the other engine', () => existsSync(socket) && existsSync(join(other, 'token')), 30_000, () => readFileSync(join(home, 'other.log'), 'utf8').slice(-2_000))
  const token = readFileSync(join(other, 'token'), 'utf8').trim()
  const client = new Client({ client: { name: 'carry', version: '0' }, tokens: async () => token }, wsTransport(async () => new WebSocket(`ws+unix://${socket}:/v1/core`)))
  await client.call('signInEngine', signIn)
  const engine: Engine = new Engine(client, async () => {
    Engine.open.delete(engine)
    client.close()
    const over = new Promise((done) => child.once('exit', done))
    child.kill()
    await over
    rmSync(sockets, { recursive: true, force: true })
  })
  return engine
}

const auth = { engineSignIn: () => signIn, goesWithout: false } as unknown as Auth
/** This app: it brings the sessions over, and then its engine starts. `place`: it took that app's place, and brings the rest too. */
export async function ours(more: () => void = () => {}, program = host, after: () => void = () => {}, place = false): Promise<Engine> {
  const local = new LocalService(auth, program, { version: '0.0.0', packaged: false })
  const carry = new Carry(installedDataDir(), dataDir(), () => `${GATEWAY}|org_acme`, more, begin, place ? async () => ({ whole: true }) : undefined)
  local.before = () => carry.before().then(after)
  await local.start()
  await until('our engine', () => local.view.state === 'ready', 60_000, () => JSON.stringify(local.view))
  const core = local.core()
  const client = new Client({ client: { name: 'carry', version: '0' }, tokens: async () => (await core.token()) ?? '' }, wsTransport(() => core.open() as never))
  const pid = Number(readFileSync(join(dataDir(), 'run', 'host.lock'), 'utf8'))
  const engine: Engine = new Engine(client, async () => {
    Engine.open.delete(engine)
    client.close()
    local.stop()
    process.kill(pid)
    await until('the end of our engine', () => {
      try {
        process.kill(pid, 0)
        return readFileSync(`/proc/${pid}/stat`, 'utf8').includes(') Z ')
      } catch {
        return true
      }
    })
  }, local)
  return engine
}

export const git = (folder: string, ...words: string[]) => execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.com', ...words], { cwd: folder, encoding: 'utf8' })
export function bakery(name: string) {
  const folder = join(home, name)
  mkdirSync(folder)
  writeFileSync(join(folder, 'README.md'), `# ${name}\n`)
  git(folder, 'init', '-q', '-b', 'main')
  git(folder, 'add', '.')
  git(folder, 'commit', '-q', '-m', 'First')
  return folder
}
export const starts = () => (existsSync(join(home, 'started.txt')) ? readFileSync(join(home, 'started.txt'), 'utf8').trim().split('\n').map((line) => JSON.parse(line) as { args: string[]; cwd: string }) : [])
export const gotten = () => readFileSync(join(home, 'got.txt'), 'utf8').slice(-600)
/** How often the agent was told this. */
export const told = (text: string) => readFileSync(join(home, 'got.txt'), 'utf8').split(text).length - 1
/** Everything in the other app's store, and which files it has. */
export function whole() {
  const db = new DatabaseSync(join(other, 'workbench.sqlite3'), { readOnly: true })
  try {
    const tables = (db.prepare("select name from sqlite_master where type = 'table' and name not like 'events_fts%'").all() as { name: string }[]).map(({ name }) => name)
    return { files: (readdirSync(other, { recursive: true }) as string[]).filter((name) => !/sqlite3-(wal|shm)$/.test(name)).toSorted(), rows: Object.fromEntries(tables.map((name) => [name, db.prepare(`select * from "${name}"`).all()])) }
  } finally {
    db.close()
  }
}
export const refs = (folder: string) => git(folder, 'for-each-ref')
/** The names of a session's saved points, without the session's own part. */
export const points = (folder: string, session: string) => git(folder, 'for-each-ref', '--format=%(objectname) %(refname)', `refs/nexus/checkpoints/${session}/`).replaceAll(session, '').trim()
/** All refs but those that this app made for its own copies. */
export const theirRefs = (folder: string, mine: string[]) => refs(folder).split('\n').filter((line) => !mine.some((id) => line.includes(`/${id}/`))).join('\n').trim()
export function ask<T>(file: string, sql: string, ...values: string[]): T[] {
  const db = new DatabaseSync(join(file, 'workbench.sqlite3'), { readOnly: true })
  try {
    return db.prepare(sql).all(...values) as T[]
  } finally {
    db.close()
  }
}
export const folderOf = (session: string) => ask<{ path: string }>(other, "select json_extract(worktree, '$.path') as path from threads where id = ?", session)[0]!.path
/** What was said, without the times. */
export const said = async (engine: Engine, session: string) => (await engine.events(session)).flatMap(({ event }) => (event.kind === 'text' || event.kind === 'message' || event.kind === 'user' ? [JSON.stringify(event)] : []))

/** What this app writes into its log. */
const lines: string[] = []
Object.assign(process, { parentPort: { postMessage: (said: { kind: string; message?: string }) => said.kind === 'log' && lines.push(said.message!) } })
export const logged = () => lines.join('\n')
export const change = (sql: string) => {
  const db = new DatabaseSync(join(other, 'workbench.sqlite3'))
  db.exec(`${sql}; pragma wal_checkpoint(truncate)`)
  db.close()
}

/** Runs the steps that the command line names, or all, each with empty homes. */
export async function runSteps(steps: Record<string, () => Promise<void>>): Promise<never> {
  const words = process.argv.slice(2)
  let failed = 0
  for (const [name, run] of Object.entries(steps).filter(([name]) => !words.length || words.some((word) => name.includes(word)))) {
    try {
      await run()
      console.log(`✓ ${name}`)
    } catch (error) {
      failed++
      console.log(`✗ ${name}\n${(error as Error).stack}`)
      for (const log of [join(home, 'other.log'), join(dataDir(), 'service.log')]) if (existsSync(log)) console.log(`${log}:\n${readFileSync(log, 'utf8').slice(-1_500)}`)
    }
    for (const engine of [...Engine.open]) await engine.end().catch(() => {})
    rmSync(other, { recursive: true, force: true })
    rmSync(dataDir(), { recursive: true, force: true })
  }
  await remove()
  process.exit(failed ? 1 : 0)
}
