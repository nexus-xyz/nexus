import { strict as assert } from 'node:assert'
import { type ChildProcess, execFileSync, spawn } from 'node:child_process'
import { chmodSync, closeSync, existsSync, openSync, readdirSync, readFileSync } from 'node:fs'
import { mkdir, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { delimiter, dirname, join, resolve } from 'node:path'
import type { Auth } from '../src/host/auth'
import type { SessionPush, WatchItem } from '../src/shared/nexus-kit/protocol/client'
import type { OperationName, Operations } from '../src/shared/nexus-kit/protocol/types'
import { fakeEnv } from './env'

// `npm run sign-in:check`: the real engine keeps a made-up sign-in, in a home of its own and with no window. The app's own
// code signs it in and out. Then the engine is started with no app at all, to see what it does by itself.
// `NEXUS_HOST_BINARY` as in dev/core-check.ts. `steps-agent.mjs` plays Claude Code, and what it gets is written down.

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
if (!existsSync(host)) throw new Error(`There is no ${host}. Set NEXUS_HOST_BINARY.`)

/** A made-up Gateway: it knows whose a token is, until that is signed out. */
const tokens = new Map([
  ['made-up-ada', 'bakery'],
  ['made-up-ada-again', 'bakery'],
  ['made-up-bob', 'bakery'],
  ['made-up-eve', 'library'],
])
/** Whether Gateway says whose a token is, and what happens as it does. */
let names = true
/** Each sign-in is an organization's key, and no person's. */
let keys = false
let named = () => {}
/** The same person signs in anew, after their sign-in ended. The engine knows them once Gateway has said whose it is. */
const anew = () => {
  tokens.delete('made-up-ada')
  const token = `made-up-ada-${newIdempotencyKey()}`
  tokens.set(token, 'bakery')
  return ada(one, token)
}
async function serve() {
  const asked: string[] = []
  const server = createServer((request, answer) => {
    const token = (request.headers.authorization ?? '').replace('Bearer ', '')
    asked.push(`${request.url} ${token}`)
    const org = tokens.get(token)
    if (request.url === '/v1/tenants/me' && org) return answer.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ tenant: { id: `t_${org}`, slug: org } }))
    // What an agent on the person's own plan needs: the organization allows plans, and Gateway opens a session.
    const says: Record<string, unknown> = { '/v1/orgs/settings': { agentSubscriptions: true }, '/v1/agents/sessions': { id: `ses_${asked.length}` }, '/v1/models?status=all': { data: [] } }
    // The engine takes nobody's word but Gateway's for whose an earlier sign-in was.
    says['/v1/auth/whoami'] = keys ? { kind: 'api_key' } : { kind: 'person', userId: token.split('-')[2] }
    if (!names) delete says['/v1/auth/whoami']
    if (names && org && request.url === '/v1/auth/whoami') answer.on('finish', () => named())
    if (org && says[request.url!]) return answer.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(says[request.url!]))
    answer.writeHead(org ? 404 : 401, { 'content-type': 'application/json' }).end(JSON.stringify({ error: { code: org ? 'not_found' : 'invalid_credential', message: 'No.' } }))
  })
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
  return { asked, url: `http://127.0.0.1:${(server.address() as AddressInfo).port}` }
}
const [one, two] = [await serve(), await serve()]

const { env, home, remove } = await fakeEnv(one.url, async (home) => {
  const bin = join(home, 'bin')
  await mkdir(bin)
  const agent = join(bin, 'agent.mjs')
  await writeFile(agent, `import { appendFileSync } from 'node:fs'
// A run that keeps no session is no agent of one: the engine has a new session named that way, and gives it the words too.
if (!process.argv.includes('--no-session-persistence')) process.stdin.on('data', (data) => appendFileSync(${JSON.stringify(join(home, 'got.txt'))}, data))
await import(${JSON.stringify(new URL('steps-agent.mjs', import.meta.url).href)})
`)
  await writeFile(join(bin, 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${agent}' "$@"\n`, { mode: 0o755 })
  return { PATH: `${bin}${delimiter}${process.env.PATH}` }
})
delete env.NEXUS_API_KEY
for (const name of Object.keys(process.env)) if (!(name in env)) delete process.env[name]
Object.assign(process.env, env)

const { serviceAddress } = await import('../src/host/paths')
const { settingsPath } = await import('../src/host/settings')
const { engineKeeps } = await import('../src/host/lastAccount')
const { cutsWindows } = await import('../src/host/core')
const { engineArgs, engineEnv, LocalService, openService, wsTransport } = await import('../src/host/local')
const { Client } = await import('../src/shared/nexus-kit/protocol/client')
const { CONTINUE } = await import('../src/shared/view-models')
const { newIdempotencyKey } = await import('../src/shared/nexus-kit/idempotency-key')
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))
async function until(what: string, look: () => unknown, limit = 30_000) {
  for (const end = Date.now() + limit; !(await look()); await wait(50)) if (Date.now() > end) throw new Error(`${what}: not in ${limit / 1000} s`)
}

let who: { gateway: string; token: string; org: string; person: string } | null = null
let base = one.url
let without = false
/** Their sign-in ended by itself, and they did not press anything. */
let expired = false
const auth = { engineSignIn: () => who, get gateway() { return { base } }, get goesWithout() { return !who && without }, get leftAccount() { return !who && !expired } } as unknown as Auth
const ada = (server = one, token = 'made-up-ada') => ({ gateway: server.url, token, org: 'bakery', person: 'ada' })
/** In the same organization, on the same computer login. */
const bob = { gateway: one.url, token: 'made-up-bob', org: 'bakery', person: 'bob' }
const app = new LocalService(auth, host, { version: '0.0.0', packaged: false })
const is = (state: string) => until(`"${state}"`, () => app.view.state === state).catch((error: Error) => Promise.reject(new Error(`${error.message}. ${JSON.stringify(app.view)}`)))
const signIn = async (next: typeof who) => {
  who = next
  expired = false
  if (next) base = next.gateway
  await app.start()
  await is('ready')
}
const signOut = async (goesOn = false) => {
  app.stop()
  who = null
  without = goesOn
  await app.start()
  await is(goesOn ? 'ready' : 'signed-out')
}

const expire = async () => {
  app.stop()
  who = null
  without = false
  expired = true
  await app.start()
  await is('signed-out')
}

/** A window of the app, with its connection as the app makes and ends it (src/host/index.ts). */
let cut = () => {}
/** A quit takes the window with it. It would else ask for an engine again. */
let quit = false
app.onChange((view) => {
  if (view.state === 'ready') quit = false
  if (cutsWindows(view)) cut()
  if (view.state === 'ready') page.reconnect()
})
const core = app.core()
const page = new Client(
  { client: { name: 'page', version: '0' }, tokens: async () => (await core.token()) ?? Promise.reject(new Error('Signed out.')) },
  { open: (events) => {
    const made = wsTransport(async () => (quit ? Promise.reject(new Error('No window.')) : core.open())).open(events)
    let over = false
    const end = (cut = () => over || ((over = true), made.close(), events.closed(4001)))
    return { ...made, send: (text) => made.send(text), close: () => ((over = true), end === cut && (cut = () => {}), made.close()) }
  } },
)
const call = <Name extends OperationName>(name: Name, args: Omit<Operations[Name]['args'], 'idempotencyKey'>) => page.call(name, { ...args, idempotencyKey: newIdempotencyKey() } as never) as Promise<Operations[Name]['answer']>
/** All that a watch brings of a session, through every connection. */
function follow(session: string) {
  const seen = { events: [] as { kind: string; status?: unknown; text?: unknown; noticeKind?: unknown }[], waits: [] as string[], live: 0, ended: undefined as string | undefined, end: () => {} }
  const watch = page.watchSession(session, 0, (item: WatchItem<SessionPush>) => {
    if (item.kind === 'ended') seen.ended = item.error.code
    if (item.kind !== 'push') return
    const { event, payload } = item.push
    if (event === 'sessionEvents') seen.events.push(...payload.events.map(({ event }) => event as (typeof seen.events)[number]))
    if (event === 'sessionLive') seen.live++
    if ((event === 'sessionLive' || event === 'sessionQueue') && payload.queue) seen.waits = payload.queue.map(({ text, held }) => `${text}${held ? ' (paused)' : ''}`)
  })
  seen.end = () => watch.end()
  return seen
}
/** How often the agent got these words. */
const got = (words: string) => (existsSync(join(home, 'got.txt')) ? readFileSync(join(home, 'got.txt'), 'utf8').split(words).length - 1 : 0)
let count = 0
/** Work under way: an agent in a turn, and a message behind it. */
async function atWork(seconds: number) {
  const name = `oven-${++count}`
  const folder = join(home, name)
  await mkdir(folder)
  const { project } = await call('addProject', { folder, picked: true })
  const { row } = await call('createSession', { project: project.id, text: `${name}, take ${seconds} seconds`, agent: 'claude', provider: 'subscription:claude:own', worktree: false })
  const seen = follow(row.id)
  await until('the turn', () => got(`${name}, take`) === 1).catch((error: Error) => Promise.reject(new Error(`${error.message}. ${got(`${name}, take`)} times. ${JSON.stringify(seen.events).slice(0, 2_000)}`)))
  await call('sendSessionMessage', { session: row.id, text: `${name} next`, delivery: 'wait' })
  await until('what waits', () => seen.waits.length === 1)
  const turns = () => seen.events.filter(({ kind }) => kind === 'turnEnd').map(({ status }) => status)
  return { name, session: row.id, seen, turns }
}
/** Nothing of it goes on: its agent got neither the words that waited nor a request to go on. */
async function stays({ name, seen }: Awaited<ReturnType<typeof atWork>>, all = readFileSync(join(home, 'got.txt'), 'utf8').split('"type":"user"').length) {
  await wait(4_000)
  assert.equal(got(`${name} next`), 0, 'a message that waited was sent for somebody else')
  assert.equal(readFileSync(join(home, 'got.txt'), 'utf8').split('"type":"user"').length, all, 'an agent was asked to go on')
  seen.end()
}

const enginePid = () => {
  try {
    const pid = Number(readFileSync(join(home, 'nexus', 'run', 'host.lock'), 'utf8'))
    process.kill(pid, 0)
    return pid
  } catch {
    return undefined
  }
}
/** The app quits, and the computer starts again: nothing of either runs. */
async function restart(signal: 'SIGTERM' | 'SIGKILL' = 'SIGTERM') {
  quit = true
  cut()
  app.stop()
  const pid = enginePid()
  if (pid) process.kill(pid, signal)
  await until('its end', () => !enginePid())
}

/** The engine started with no app: the token that it signs itself in with. */
async function alone(): Promise<string | undefined> {
  await restart()
  const from = one.asked.length
  const errors = openSync(join(home, 'nexus', 'service.log'), 'a')
  const child: ChildProcess = spawn(host, ['local', ...engineArgs(base), '--app-program', host], { stdio: ['ignore', 'ignore', errors], env: engineEnv(process.env, true) })
  closeSync(errors)
  const token = () => readFileSync(join(home, 'nexus', 'token'), 'utf8').trim()
  await until('the engine', () => enginePid() === child.pid && serviceAddress())
  const client = new Client({ client: { name: 'alone', version: '0' }, tokens: token }, wsTransport(() => Promise.resolve(openService(serviceAddress()!))))
  try {
    // Its answer waits for its own try to sign in.
    await client.call('listSessions', {})
    await wait(1_000)
    const asked = one.asked.slice(from).find((line) => line.startsWith('/v1/tenants/me'))
    return asked?.split(' ')[1]
  } finally {
    client.close()
    child.kill()
    await until('its end', () => !enginePid())
  }
}
/** The made-up agents that are open now: one goes on after its turn, for the next message. */
const running = () => execFileSync('ps', ['-eo', 'pid=,args='], { encoding: 'utf8' }).split('\n').filter((line) => line.includes(join(home, 'bin', 'agent.mjs')) && line.includes('--input-format'))
/** The message that waits first. */
const queued = (session: string) =>
  new Promise<string>((done, fail) => {
    const watch = page.watchSession(session, 0, (item: WatchItem<SessionPush>) => {
      if (item.kind === 'push' && item.push.event === 'sessionLive') {
        watch.end()
        const first = item.push.payload.queue?.[0]?.turn
        if (first) done(first)
        else fail(new Error('Nothing waits.'))
      }
    })
  })
/** What the person signed in now sees: the ids of their sessions, and whether the engine knows who they are. */
async function sees() {
  const { rows, personUnknown } = await call('listSessions', { limit: 200 })
  return { ids: rows.map(({ id }) => id), unknown: !!personUnknown }
}
/** Once Gateway has said whose the sign-in is, which is a moment after it. */
const isNamed = () => until('whose the sign-in is', async () => !(await sees()).unknown)
/** Nothing of the session is there for the person signed in now. */
async function hidden({ session, seen }: Awaited<ReturnType<typeof atWork>>, terminal: string) {
  await isNamed()
  assert.ok(!(await sees()).ids.includes(session), 'it is in the list')
  const refused = async (what: Promise<unknown>) => assert.equal(await what.then(() => 'an answer', (error: { code?: string }) => error.code), who ? 'session_not_found' : 'engine_signed_out')
  await refused(call('getSession', { session }))
  await refused(call('listSessionEvents', { session, after: 0, limit: 10 }))
  await refused(call('listTerminals', { session }))
  await refused(call('writeTerminal', { session, terminal, data: '' } as never))
  await refused(call('sendSessionMessage', { session, text: 'not mine', delivery: 'wait' }))
  await refused(call('updateSession', { session, title: 'Not mine' }))
  await refused(call('deleteSession', { session }))
  // The watch of before, and a new one.
  const again = follow(session)
  if (who) await until('the end of both watches', () => [seen, again].every(({ ended }) => ended === 'session_not_found'))
  // With no account a watch waits for a sign-in.
  else await wait(1_500)
  again.end()
  assert.deepEqual([again.events, again.waits], [[], []])
}
/** What the session does now. */
const live = (session: string) =>
  new Promise<Extract<SessionPush, { event: 'sessionLive' }>['payload']>((done) => {
    const watch = page.watchSession(session, 0, (item: WatchItem<SessionPush>) => {
      if (item.kind !== 'push' || item.push.event !== 'sessionLive') return
      watch.end()
      done(item.push.payload)
    })
  })
/** Every file of the made-up home that has the word in it, but the app's own store. */
const files = (word: string) => readdirSync(home, { recursive: true, withFileTypes: true }).filter((one) => one.isFile() && readFileSync(join(one.parentPath, one.name)).includes(word)).map((one) => join(one.parentPath, one.name).slice(home.length + 1))
const store = join(dirname(settingsPath()), 'vault.json')
const wide = process.platform === 'linux'

const steps: Record<string, () => Promise<void>> = {
  'start, quit, start again: the engine signs itself in, and the token is in its own store only': async () => {
    await mkdir(dirname(settingsPath()), { recursive: true })
    await signIn(ada())
    const { pid } = JSON.parse(readFileSync(join(home, 'nexus', 'run', 'engine.json'), 'utf8')) as { pid: number }
    assert.equal(pid, enginePid())
    if (wide) assert.deepEqual(files('made-up-ada'), [store.slice(home.length + 1)])
    assert.equal(await alone(), 'made-up-ada')
    // The app comes back to it, twice.
    for (let round = 0; round < 2; round++) {
      await signIn(ada())
      await restart(round ? 'SIGTERM' : 'SIGKILL')
    }
    assert.equal(await alone(), 'made-up-ada')
  },
  'a sign-out leaves nothing behind': async () => {
    await signIn(ada())
    const before = enginePid()
    await signOut()
    assert.equal(enginePid(), before, 'the engine was ended')
    assert.equal(app.view.signInLeft, undefined)
    assert.equal(engineKeeps(), false)
    assert.deepEqual(files('made-up-ada'), [])
    assert.equal(await alone(), undefined)
  },
  'a sign-out while the engine is down: it is started once, to forget': async () => {
    await signIn(ada())
    await restart('SIGKILL')
    await signOut()
    assert.equal(engineKeeps(), false)
    assert.deepEqual(files('made-up-ada'), [])
    assert.equal(await alone(), undefined)
  },
  'signed out, and on without an account: no agent of the account goes on, and the engine stays': async () => {
    await signIn(ada())
    const work = await atWork(60)
    const before = enginePid()
    await signOut(true)
    assert.equal(enginePid(), before)
    if (wide) assert.deepEqual(running(), [])
    assert.deepEqual(files('made-up-ada'), [])
    await stays(work)
    // The next start finds an engine with nobody in it, and leaves it.
    app.stop()
    await signOut(true)
    assert.equal(enginePid(), before)
    assert.equal(await alone(), undefined)
  },
  'another person signs in: the first is gone': async () => {
    await signIn(ada())
    await signOut()
    await signIn({ gateway: one.url, token: 'made-up-eve', org: 'library', person: 'eve' })
    assert.equal(await alone(), 'made-up-eve')
    assert.deepEqual(files('made-up-ada'), [])
    // And with no sign-out between, as when the organization changes.
    await signIn(ada())
    assert.equal(await alone(), 'made-up-ada')
    assert.deepEqual(files('made-up-eve'), [])
  },
  'a sign-out stops the work of the account; what waited stays, and the window goes on with it after the next sign-in': async () => {
    await signIn(ada())
    const work = await atWork(60)
    await signOut()
    if (wide) assert.deepEqual(running(), [])
    assert.equal(app.view.stillRunning, undefined)
    const before = work.seen.live
    await signIn(ada(one, 'made-up-ada-again'))
    await until('the session in the window', () => work.seen.live > before)
    await until('the end of the turn', () => work.turns().length === 1)
    assert.deepEqual([work.turns(), work.seen.waits, work.seen.ended], [['interrupted'], [`${work.name} next (paused)`], undefined])
    await stays(work)
    // Never told that it is gone, and it takes a new message.
    await call('changeQueuedMessage', { session: work.session, message: (await queued(work.session)), change: { kind: 'sendNow' } })
    await until('the message that waited', () => got(`${work.name} next`) === 1)
  },
  'the sign-in ended by itself: the work goes on, and the same person finds it': async () => {
    await signIn(ada())
    const work = await atWork(8)
    const [before, agents] = [enginePid(), running().length]
    await expire()
    // Also when the app is opened again.
    await expire()
    assert.equal(enginePid(), before)
    assert.equal(engineKeeps(), true)
    await wait(1_000)
    if (wide) assert.equal(running().length, agents, 'the agent was stopped')
    await signIn(ada(one, 'made-up-ada-again'))
    await until('both turns', () => work.turns().length === 2)
    assert.deepEqual([work.turns(), work.seen.waits, work.seen.ended, got(`${work.name} next`)], [['completed', 'completed'], [], undefined, 1])
    work.seen.end()
  },
  'another person in the same organization, with no sign-out between: the first one’s work stops, and nothing of it goes on': async () => {
    for (const ends of [undefined, expire]) {
      await signIn(ada())
      const work = await atWork(60)
      await ends?.()
      await signIn(bob)
      if (wide) assert.deepEqual(running(), [])
      await stays(work)
      // Nor when the computer starts again, for either of them.
      await restart()
      await signIn(bob)
      await stays(work)
      await signIn(ada())
      await stays(work)
      await signOut()
    }
  },
  'two people of one organization, one after the other: each finds their own sessions, waiting messages and terminals, and nothing of the other': async () => {
    const begin = async (who: Parameters<typeof signIn>[0]) => {
      await signIn(who)
      const work = await atWork(60)
      const { terminal } = await call('openTerminal', { session: work.session, cols: 80, rows: 24 })
      return { ...work, terminal: terminal.id }
    }
    const back = async (who: Parameters<typeof signIn>[0], { session, name, terminal }: Awaited<ReturnType<typeof begin>>, open = true) => {
      await signIn(who)
      await isNamed()
      const { queue } = await live(session)
      assert.deepEqual(queue!.map(({ text, held }) => [text, held]), [[`${name} next`, true]])
      const { terminals } = await call('listTerminals', { session })
      assert.equal(terminals.some(({ id }) => id === terminal), open)
    }
    const hers = await begin(ada())
    // With no sign-out between, and with one.
    const theirs = await begin(bob)
    await hidden(hers, hers.terminal)
    await signOut()
    await back(ada(), hers)
    await hidden(theirs, theirs.terminal)
    await signOut()
    await back(bob, theirs)
    await hidden(hers, hers.terminal)
    // With no account neither shows. What is made there belongs to nobody, so it shows to both.
    await signOut(true)
    await hidden(hers, hers.terminal)
    await hidden(theirs, theirs.terminal)
    const folder = join(home, 'no-account')
    await mkdir(folder)
    const { project } = await call('addProject', { folder, picked: true })
    const { row } = await call('createSession', { project: project.id, text: 'hello', agent: 'claude', provider: 'subscription:claude:own', worktree: false })
    for (const one of [bob, ada()]) {
      await signIn(one)
      await isNamed()
      assert.ok((await sees()).ids.includes(row.id))
    }
    // The same after a restart of the computer, which ends the terminals.
    await restart()
    await back(ada(), hers, false)
    await hidden(theirs, theirs.terminal)
    await signOut(true)
    assert.ok((await sees()).ids.includes(row.id))
    await signOut()
  },
  'two people of one organization: a schedule shows to its own person, and nobody else can run it': async () => {
    await signIn(ada())
    await isNamed()
    const folder = join(home, 'schedules')
    await mkdir(folder)
    const { project } = await call('addProject', { folder, picked: true })
    await call('addSchedule', { project: project.id, prompt: 'made by ada', when: { kind: 'interval', minutes: 60 }, agent: 'claude', provider: 'subscription:claude:own', worktree: false })
    const { schedules: [hers] } = await call('listSchedules', {})
    await signIn(bob)
    await isNamed()
    assert.deepEqual((await call('listSchedules', {})).schedules, [])
    await assert.rejects(call('runSchedule', { schedule: hers!.id }))
    await wait(2_000)
    assert.equal(got('made by ada'), 0)
    await signOut(true)
    assert.deepEqual((await call('listSchedules', {})).schedules, [])
    await signOut()
    await signIn(ada())
    await isNamed()
    assert.deepEqual((await call('listSchedules', {})).schedules.map(({ id }) => id), [hers!.id])
    await signOut()
  },
  'Gateway does not say whose the sign-in is: the engine says that sessions and schedules can be missing, and shows them once it knows': async () => {
    await signIn(ada())
    const work = await atWork(60)
    await isNamed()
    const { projects } = await call('listProjects', {})
    const { schedule } = await call('addSchedule', { project: projects[0]!.id, prompt: 'later', when: { kind: 'interval', minutes: 60 }, agent: 'claude', provider: 'subscription:claude:own', worktree: false })
    await restart()
    names = false
    try {
      await signIn(anew())
      assert.deepEqual([(await sees()).unknown, (await sees()).ids.includes(work.session)], [true, false])
      const { schedules, personUnknown } = await call('listSchedules', {})
      assert.deepEqual([personUnknown, schedules], [true, []])
      assert.equal(await call('runSchedule', { schedule: schedule.id }).then(() => 'an answer', (error: { code?: string }) => error.code), 'engine_signed_out')
      names = true
      await until('the session', async () => (await sees()).ids.includes(work.session), 90_000)
      assert.equal((await sees()).unknown, false)
      const now = await call('listSchedules', {})
      assert.deepEqual([!!now.personUnknown, now.schedules.some(({ id }) => id === schedule.id)], [false, true])
      await call('deleteSchedule', { schedule: schedule.id })
    } finally {
      names = true
      tokens.set('made-up-ada', 'bakery')
    }
    work.seen.end()
    await signOut()
  },
  'work that a quit cut goes on for its own person only': async () => {
    await signIn(ada())
    const work = await atWork(20)
    work.seen.end()
    await restart()
    // The engine keeps their sign-in, and would go on for them before another one is here. This one has ended meanwhile.
    tokens.delete('made-up-ada')
    await signIn(bob)
    await stays(work)
    tokens.set('made-up-ada', 'bakery')
    await signIn(ada(one, 'made-up-ada-again'))
    await until('the message that waited', () => got(`${work.name} next`) > 0, 40_000)
    await wait(3_000)
    assert.equal(got(`${work.name} next`), 1)
    await signOut()
  },
  'a sign-out where the administrator allows no sessions any more: the work of the account stops, the engine ends, and none starts': async () => {
    await signIn(ada())
    const work = await atWork(60)
    const before = enginePid()!
    app.stop()
    quit = true
    cut()
    const later = new LocalService(auth, host, { version: '0.0.0', packaged: false, allowed: Promise.resolve(false) }, undefined, { look: 100 })
    // Signed in, the turn goes on.
    await later.start()
    await wait(3_000)
    assert.equal(enginePid(), before)
    who = null
    without = false
    await later.start()
    await until('its end', () => !enginePid(), 20_000)
    if (wide) assert.deepEqual(running(), [])
    assert.deepEqual(files('made-up-ada'), [])
    // With none to reach, none is started for it.
    await later.start()
    await wait(2_000)
    assert.equal(enginePid(), undefined)
    assert.equal(later.view.state, 'not-allowed')
    later.stop()
    await stays(work)
    // Allowed again: what waited is there, for its own person.
    await signIn(ada())
    await until('what waits', () => queued(work.session).then(() => true, () => false))
    assert.equal(got(`${work.name} next`), 0)
    await signOut()
  },
  'a cut turn that waits: Resume goes on with it, then with what waited, each once, and leaves what the person paused': async () => {
    // The engine goes on by itself only where it knows that it is the same person.
    keys = true
    for (const more of [[], ['next', 'after that', 'mine']]) {
      // New ones: the engine remembers whose each sign-in is.
      const key = `made-up-key-${newIdempotencyKey()}`
      tokens.set(key, 'bakery')
      await signIn(ada(one, key))
      const work = await atWork(60)
      const queue = async () => (await live(work.session)).queue ?? []
      if (more.length) {
        for (const words of more.slice(1)) await call('sendSessionMessage', { session: work.session, text: `${work.name} ${words}`, delivery: 'wait' })
        await until('three that wait', () => work.seen.waits.length === 3)
        await call('changeQueuedMessage', { session: work.session, message: (await queue())[2]!.turn, change: { kind: 'hold', held: true } })
      } else await call('changeQueuedMessage', { session: work.session, message: await queued(work.session), change: { kind: 'cancel' } })
      await restart()
      // It ended meanwhile. Else the engine signs itself in with it, and goes on.
      tokens.delete(key)
      const before = got(CONTINUE)
      try {
        await signIn(anew())
        await until('the end of the turn', () => work.turns().length === 1, 8_000).catch((error: Error) => Promise.reject(new Error(`${error.message}. ${JSON.stringify(work.seen.events.slice(-6))}`)))
        await wait(3_000)
        assert.equal(got(CONTINUE), before, 'it went on by itself')
        // What the page's line goes by (models/sessions/timeline.ts, `noticeOf`).
        assert.deepEqual(work.seen.events.flatMap(({ kind, noticeKind }) => (kind === 'notice' ? [noticeKind] : [])), [{ type: 'cut', by: 'quit' }])
        assert.deepEqual((await queue()).map(({ text, held, heldBy }) => [text, held, heldBy]), more.map((words) => [`${work.name} ${words}`, true, words === 'mine' ? 'person' : 'engine']))
        // Not behind what waits. The app takes one back that is queued (models/sessions/outbox.ts, `goesOn`).
        assert.equal((await call('sendSessionMessage', { session: work.session, text: CONTINUE, delivery: 'wait' })).queued, false)
        await until('the turns', () => work.turns().length === (more.length ? 4 : 2))
        await wait(2_000)
      } finally {
        tokens.set('made-up-ada', 'bakery')
      }
      assert.equal(got(CONTINUE), before + 1)
      const all = readFileSync(join(home, 'got.txt'), 'utf8')
      const places = [all.lastIndexOf(CONTINUE), ...more.slice(0, 2).map((words) => all.indexOf(`${work.name} ${words}`))]
      assert.deepEqual(places, [...places].sort((a, b) => a - b), 'not in their order')
      assert.deepEqual(['next', 'after that', 'mine'].map((words) => got(`${work.name} ${words}`)), more.length ? [1, 1, 0] : [0, 0, 0])
      assert.deepEqual((await queue()).map(({ text }) => text), more.length ? [`${work.name} mine`] : [])
      work.seen.end()
      await signOut()
    }
    keys = false
  },
  'Resume in the moment in which the engine goes on by itself: one turn': async () => {
    // It goes on when Gateway has said whose the new sign-in is.
    for (const after of [0, 20, 60, 150, 300, 500, 900]) {
      await signIn(ada())
      const work = await atWork(60)
      await restart()
      const before = got(CONTINUE)
      const next = anew()
      let press: Promise<string> | undefined
      named = () => {
        press ??= wait(after).then(async () => {
          const { queued, turn } = await call('sendSessionMessage', { session: work.session, text: CONTINUE, delivery: 'wait' })
          // As the app does (models/sessions/outbox.ts, `goesOn`).
          if (queued) await call('changeQueuedMessage', { session: work.session, message: turn, change: { kind: 'cancel' } })
          return queued ? 'the engine was first' : 'the press was first'
        })
      }
      try {
        await signIn(next)
        await until('the message that waited', () => got(`${work.name} next`) > 0)
        await wait(2_500)
      } finally {
        named = () => {}
        tokens.set('made-up-ada', 'bakery')
      }
      console.log(`  ${after} ms: ${await press}, ${got(CONTINUE) - before} times`)
      assert.deepEqual([got(CONTINUE) - before, got(`${work.name} next`)], [1, 1])
      work.seen.end()
      await signOut()
    }
  },
  'the store takes no change at the sign-out: the app says so, and the next start makes up for it': async () => {
    if (!wide || process.getuid?.() === 0) return console.log('  not here: it needs a folder that this user may not write to')
    for (const goesOn of [false, true]) {
      await signIn(ada())
      chmodSync(dirname(settingsPath()), 0o500)
      try {
        await signOut(goesOn)
        assert.equal(app.view.signInLeft, true, JSON.stringify(app.view))
        assert.equal(engineKeeps(), true)
      } finally {
        chmodSync(dirname(settingsPath()), 0o700)
      }
      await restart()
      await signOut(goesOn)
      assert.equal(app.view.signInLeft, undefined)
      assert.equal(engineKeeps(), false)
      assert.deepEqual(files('made-up-ada'), [])
      assert.equal(await alone(), undefined)
    }
  },
  'the engine was started for another server: it makes way once, and the new one keeps the new sign-in': async () => {
    await signIn(ada())
    const before = enginePid()
    await signIn(ada(two))
    assert.notEqual(enginePid(), before)
    const after = enginePid()
    await wait(2_000)
    assert.equal(enginePid(), after, 'it was started again and again')
    await restart()
    // The kept one is for the second server: an engine for the first does not use it, and does not ask there.
    base = one.url
    assert.equal(await alone(), undefined)
    await signOut()
    assert.deepEqual(files('made-up-ada'), [])
  },
  'Gateway ended the sign-in: the engine forgets it by itself': async () => {
    base = one.url
    await signIn(ada())
    tokens.delete('made-up-ada')
    await alone().catch(() => {})
    tokens.set('made-up-ada', 'bakery')
    assert.equal(await alone(), undefined)
  },
}

const chosen = process.argv.slice(2)
let failed = 0
for (const [name, step] of Object.entries(steps)) {
  if (chosen.length && !chosen.some((words) => name.includes(words))) continue
  keys = false
  try {
    await step()
    console.log(`✓ ${name}`)
  } catch (error) {
    failed++
    console.error(`✗ ${name}\n${(error as Error).stack}`)
  }
}
page.close()
await restart('SIGKILL').catch(() => {})
if (failed && existsSync(join(home, 'nexus', 'service.log'))) console.error(readFileSync(join(home, 'nexus', 'service.log'), 'utf8').slice(-4_000))
await remove().catch(() => {})
process.exit(failed ? 1 : 0)
