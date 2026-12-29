import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { mkdir, writeFile } from 'node:fs/promises'
import { createServer, type IncomingMessage } from 'node:http'
import type { AddressInfo } from 'node:net'
import { delimiter, join, resolve } from 'node:path'
import type { Auth } from '../src/host/auth'
import type { SessionPush, WatchItem } from '../src/shared/nexus-kit/protocol/client'
import type { OperationName, Operations } from '../src/shared/nexus-kit/protocol/types'
import { fakeEnv } from './env'

// `npm run org-switch:check`: one person switches between two of their organizations while an agent works, as the
// app does it (src/host/local.ts `moved`). The real engine, in a home of its own; `probe-agent.mjs` plays Claude Code
// and calls the MCP servers the engine gave its run: `nexus_app` over HTTP, and `nexus_browser` on the app's socket.
// `NEXUS_HOST_BINARY` as in dev/core-check.ts.

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
if (!existsSync(host)) throw new Error(`There is no ${host}. Set NEXUS_HOST_BINARY.`)

/** A made-up Gateway, as the real one: each switch makes a new token, and the ones before stay good. */
const tokens = new Map<string, { org: string; person: string }>()
/** Each request with a good token, and whether the app sent it (its own reads carry `x-sent-by: app`). */
const heard: { method: string; path: string; token: string; app: boolean }[] = []
/** Session sync's store: each event Gateway took, by thread and number, and whose sign-in sent it. */
const synced: { thread: string; seq: number; org: string; person: string }[] = []
/** Each person's devices. Gateway trusts a sign-in alone, so a device the app registers is trusted at once. */
const devices = new Map<string, { id: string; name: string; encryptionKey: string; signingKey: string; state: string; createdAt: string }[]>()
/** The app's reads of the device list do not get through for a while, as on a network with a hiccup. */
let devicesDown = false
const bodyOf = (request: IncomingMessage) =>
  new Promise<string>((done) => {
    let text = ''
    request.on('data', (chunk: Buffer) => (text += chunk.toString()))
    request.on('end', () => done(text))
  })
/** The cloud sessions Gateway started, each in the organization of the token that started it. */
const cloud = new Map<string, { org: string; title: string }>()
const server = createServer(async (request, answer) => {
  const token = (request.headers.authorization ?? '').replace('Bearer ', '')
  const who = tokens.get(token)
  const json = (status: number, body: unknown) => answer.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(body))
  if (!who) return json(401, { error: { code: 'invalid_credential', message: 'No.' } })
  const [method, path] = [request.method ?? 'GET', request.url!]
  heard.push({ method, path, token, app: request.headers['x-sent-by'] === 'app' })
  const sent = method === 'GET' ? '' : await bodyOf(request)
  if (path === '/v1/devices') {
    if (devicesDown && request.headers['x-sent-by'] === 'app') return json(503, { error: { code: 'unavailable', message: 'Not now.' } })
    const mine = devices.get(who.person) ?? []
    devices.set(who.person, mine)
    if (method !== 'POST') return json(200, { trust: 'gateway', devices: mine })
    const { name, encryptionKey, signingKey } = JSON.parse(sent) as { name: string; encryptionKey: string; signingKey: string }
    mine.push({ id: `dev_${who.person}_${mine.length + 1}`, name, encryptionKey, signingKey, state: 'trusted', createdAt: new Date().toISOString() })
    return json(200, mine.at(-1))
  }
  const thread = /^\/v1\/threads\/([0-9a-f-]{36})(\/events)?$/.exec(path)
  if (thread) {
    const [, id = '', events] = thread
    const stored = () => synced.filter((one) => one.thread === id).map((one) => one.seq)
    if (events && method === 'POST') {
      for (const { seq } of (JSON.parse(sent) as { events: { seq: number }[] }).events) if (!stored().includes(seq)) synced.push({ thread: id, seq, org: who.org, person: who.person })
      return json(200, { threadId: id, lastSeq: Math.max(...stored()) })
    }
    if (!events && method === 'GET') return stored().length ? json(200, { threadId: id, lastSeq: Math.max(...stored()) }) : json(404, { error: { code: 'thread_not_found', message: 'No.' } })
  }
  const session = (id: string) => ({ id, state: 'running', title: cloud.get(id)!.title, location: 'cloud' })
  if (method === 'POST' && path === '/v1/sessions') {
    const id = `cs_${[...Array(40)].map(() => Math.floor(Math.random() * 16).toString(16)).join('')}`
    cloud.set(id, { org: who.org, title: (JSON.parse(sent) as { title: string }).title })
    return json(200, session(id))
  }
  // Another organization's session is not there for this token.
  const read = /^\/v1\/sessions\/(cs_[0-9a-f]{40})$/.exec(path)?.[1]
  if (read) return cloud.get(read)?.org === who.org ? json(200, session(read)) : json(404, { error: { code: 'not_found', message: 'No.' } })
  const says: Record<string, unknown> = {
    '/v1/tenants/me': { tenant: { id: `t_${who.org}`, slug: who.org }, user: { id: who.person } },
    '/v1/auth/whoami': { kind: 'person', userId: who.person, tenantId: `t_${who.org}` },
    // Session sync uploads each event's usage only: no key is needed for it.
    '/v1/orgs/settings': { agentSubscriptions: true, sessionContent: 'never' },
    '/v1/agents/sessions': { id: `ses_${Math.random().toString(36).slice(2)}` },
    '/v1/models?status=all': { data: [] },
  }
  const body = says[request.url!]
  return body ? json(200, body) : json(404, { error: { code: 'not_found', message: 'No.' } })
})
await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
const gateway = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
/** A sign-in of `person` in `org`, as Gateway's switch makes one. */
let made = 0
function token(person: string, org: string) {
  const one = `made-up-${person}-${org}-${++made}`
  tokens.set(one, { org, person })
  return { gateway, token: one, org, person }
}

const { env, home, remove } = await fakeEnv(gateway, async (home) => {
  const bin = join(home, 'bin')
  await mkdir(bin)
  const agent = new URL('probe-agent.mjs', import.meta.url).pathname
  await writeFile(join(bin, 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${agent}' "$@"\n`, { mode: 0o755 })
  return { PATH: `${bin}${delimiter}${process.env.PATH}` }
})
delete env.NEXUS_API_KEY
for (const name of Object.keys(process.env)) if (!(name in env)) delete process.env[name]
Object.assign(process.env, env)

const { cutsWindows } = await import('../src/host/core')
const { LocalService, wsTransport } = await import('../src/host/local')
const { Remote } = await import('../src/host/remote')
const { Client } = await import('../src/shared/nexus-kit/protocol/client')
const { newIdempotencyKey } = await import('../src/shared/nexus-kit/idempotency-key')
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))
async function until(what: string, look: () => unknown, limit = 30_000) {
  for (const end = Date.now() + limit; !(await look()); await wait(50)) if (Date.now() > end) throw new Error(`${what}: not in ${limit / 1000} s`)
}

let who: ReturnType<typeof token> | null = null
/** The app's own calls of Gateway, with the sign-in of now (src/host/remote.ts reads and adds this computer's device). */
async function ask(path: string, body?: unknown) {
  const answer = await fetch(`${gateway}${path}`, { method: body ? 'POST' : 'GET', headers: { authorization: `Bearer ${who?.token}`, 'x-sent-by': 'app', 'content-type': 'application/json' }, body: body ? JSON.stringify(body) : undefined })
  if (!answer.ok) throw new Error(`Gateway answered ${answer.status} for ${path}`)
  return answer.json() as Promise<unknown>
}
const auth = { engineSignIn: () => who, get gateway() { return { base: gateway, get: ask, post: ask } }, goesWithout: false, get leftAccount() { return !who } } as unknown as Auth
const app = new LocalService(auth, host, { version: '0.0.0', packaged: false })
/** Each state the engine was in, in order: a smooth switch never leaves `ready`. */
const states: string[] = []
const is = (state: string) => until(`"${state}"`, () => app.view.state === state).catch((error: Error) => Promise.reject(new Error(`${error.message}. ${JSON.stringify(app.view)}`)))
let cut = () => {}
app.onChange((view) => {
  if (states.at(-1) !== view.state) states.push(view.state)
  if (cutsWindows(view)) cut()
  if (view.state === 'ready') page.reconnect()
})
const core = app.core()
const page = new Client(
  // It shows reviews of agents of the person's own, as the app's window does (src/renderer/src/services/core.ts).
  { client: { name: 'page', version: '0' }, tokens: async () => (await core.token()) ?? Promise.reject(new Error('Signed out.')), screenWork: { customAgents: () => {} } },
  {
    open: (events) => {
      const made = wsTransport(async () => core.open()).open(events)
      let over = false
      cut = () => over || ((over = true), made.close(), events.closed(4001))
      return { ...made, close: () => ((over = true), made.close()) }
    },
  },
)
const call = <Name extends OperationName>(name: Name, args: Omit<Operations[Name]['args'], 'idempotencyKey'>) => page.call(name, { ...args, idempotencyKey: newIdempotencyKey() } as never) as Promise<Operations[Name]['answer']>

/** The person signs in, as at a start or as another person: the engine starts over. */
async function signIn(next: ReturnType<typeof token>) {
  who = next
  await app.start()
  await is('ready')
}
/** The same person goes to another organization of theirs, as the app does it. */
async function move(next: ReturnType<typeof token>) {
  who = next
  const from = states.length
  await app.moved()
  await is('ready')
  return states.slice(from)
}
const sees = async () => (await call('listSessions', { limit: 200 })).rows.map(({ id }) => id)

/** What the agent's tools answered, by probe. */
const probes = () => (existsSync(join(home, 'probes.jsonl')) ? readFileSync(join(home, 'probes.jsonl'), 'utf8').trim().split('\n').filter(Boolean).map((line) => JSON.parse(line) as { n: number; app?: number; terminals?: string; browser?: string; terminal?: string; servers?: string[]; error?: string; tool?: string; refused?: boolean; answer?: unknown }) : [])
let probed = 0
/** The agent calls its tools once more: the usual ones, or the one `ask` names. */
async function probe(ask?: { tool: string; arguments?: Record<string, unknown> }) {
  const n = ++probed
  writeFileSync(join(home, `probe-${n}`), ask ? JSON.stringify(ask) : '')
  await until(`probe ${n}`, () => probes().some((one) => one.n === n), 60_000)
  return probes().find((one) => one.n === n)!
}
/** The tools of the run work: `nexus_app` answers, its long command still runs, and the app's socket takes the browser's credential. */
function works(answer: Awaited<ReturnType<typeof probe>>, when: string) {
  assert.equal(answer.app, 200, `${when}: nexus_app refused the run: ${answer.terminals}`)
  assert.match(answer.terminals ?? '', /sleep 600/, `${when}: the long command is gone: ${answer.terminals}`)
  assert.doesNotMatch(answer.terminals ?? '', /"(exited|stopped|killed)"/, `${when}: the long command ended: ${answer.terminals}`)
  assert.doesNotMatch(answer.browser ?? '', /invalid or expired/i, `${when}: the browser's credential was refused: ${answer.browser}`)
}
/** The programs running from `file`: this check's own, as another copy of the repository may run its check at the same time. */
const running = (file: string) =>
  execFileSync('ps', ['-eo', 'args='], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 })
    .split('\n')
    .filter((line) => line.includes(file))
const agents = () => running(new URL('probe-agent.mjs', import.meta.url).pathname).filter((line) => line.includes('--input-format')).length

async function working() {
  // A new agent, with no probe of the one before.
  for (const name of readdirSync(home)) if (name.startsWith('probe')) rmSync(join(home, name))
  probed = 0
  const folder = join(home, `oven-${Date.now()}`)
  await mkdir(folder)
  const { project } = await call('addProject', { folder, picked: true })
  const { row } = await call('createSession', { project: project.id, text: 'work with the tools', agent: 'claude', provider: 'subscription:claude:own', worktree: false })
  await until('the agent starts its tools', () => probes().some((one) => one.n === 0), 60_000)
  const first = probes().find((one) => one.n === 0)!
  assert.match(first.terminal ?? '', /oven|running|sleep/i, `the long command did not start: ${JSON.stringify(first)}`)
  return row.id
}
const turnEnded = (session: string) =>
  new Promise<void>((done) => {
    const watch = page.watchSession(session, 0, (item: WatchItem<SessionPush>) => {
      if (item.kind === 'push' && item.push.event === 'sessionEvents' && item.push.payload.events.some(({ event }) => (event as { kind?: string }).kind === 'turnEnd')) {
        watch.end()
        done()
      }
    })
  })

/** A short turn in a project of its own (`probe-agent.mjs` answers "say hello" and ends). */
async function greeting() {
  const folder = join(home, `hello-${Date.now()}`)
  await mkdir(folder)
  const { project } = await call('addProject', { folder, picked: true })
  const { row } = await call('createSession', { project: project.id, text: 'say hello', agent: 'claude', provider: 'subscription:claude:own', worktree: false })
  return row.id
}
/** How far the engine's events of `session` go, and whether a turn of it ended, as its watch tells. */
function followed(session: string) {
  const seen = { last: 0, ended: false, end: () => {} }
  const watch = page.watchSession(session, 0, (item: WatchItem<SessionPush>) => {
    if (item.kind !== 'push' || item.push.event !== 'sessionEvents') return
    for (const { seq, event } of item.push.payload.events) {
      seen.last = Math.max(seen.last, Number(seq))
      if ((event as { kind?: string }).kind === 'turnEnd') seen.ended = true
    }
  })
  seen.end = () => watch.end()
  return seen
}
/** Session sync works as `sign`: the engine's backend for it read the device list (the app's own reads do not count). */
const syncsAs = (sign: ReturnType<typeof token>) => until(`session sync is on in ${sign.org}`, () => heard.some((one) => one.token === sign.token && one.path === '/v1/devices' && !one.app), 20_000)
/** The threads Gateway's session sync holds from `person` in `org`. */
const threadsOf = (org: string, person: string) => [...new Set(synced.filter((one) => one.org === org && one.person === person).map((one) => one.thread))]
/** Gateway holds each of the engine's `last` events of `org`'s one thread, numbered 0 to `last` - 1: none is missing. */
function whole(what: string, org: string, seen: { last: number }) {
  const holds = () => {
    const [thread, ...more] = threadsOf(org, 'ada')
    const seqs = new Set(synced.filter((one) => one.thread === thread).map((one) => one.seq))
    return !!thread && !more.length && seen.last > 0 && seqs.size === seen.last && [...Array(seen.last).keys()].every((n) => seqs.has(n))
  }
  return until(what, holds).catch((error: Error) => {
    const held = threadsOf(org, 'ada').map((thread) => `${thread}: ${synced.filter((one) => one.thread === thread).map((one) => one.seq)}`)
    throw new Error(`${error.message}. The engine has ${seen.last} events; Gateway holds ${held.join('; ') || 'none'}`)
  })
}

/** `probe-acp.mjs`: an agent of the person's own. The engine runs it with the project's folder as its own. */
const acpAgent = new URL('probe-acp.mjs', import.meta.url).pathname
type AcpProbe = { n: number; list?: number; current?: number; said?: string; error?: string }
const acpProbes = (folder: string): AcpProbe[] =>
  existsSync(join(folder, 'acp-probes.jsonl'))
    ? readFileSync(join(folder, 'acp-probes.jsonl'), 'utf8').trim().split('\n').filter(Boolean).map((line) => JSON.parse(line) as AcpProbe)
    : []
async function acpProbe(folder: string, n: number) {
  writeFileSync(join(folder, `acp-probe-${n}`), '')
  await until(`agent of the person's own, probe ${n}`, () => acpProbes(folder).some((one) => one.n === n), 60_000).catch((error: Error) =>
    Promise.reject(new Error(`${error.message}, with ${acpAgents()} agent(s) of the person's own running`)),
  )
  return acpProbes(folder).find((one) => one.n === n)!
}
/** The run's Nexus tools answer, for its own session. */
function acpWorks(answer: AcpProbe, session: string, when: string) {
  assert.equal(answer.list, 200, `${when}: the run's tools were refused: ${JSON.stringify(answer)}`)
  assert.equal(answer.current, 200, `${when}: the run's tool call was refused: ${JSON.stringify(answer)}`)
  assert.ok(answer.said?.includes(session), `${when}: the tool did not answer for the run's session: ${JSON.stringify(answer)}`)
}
const acpAgents = () => running(acpAgent).length

/**
 * In the person's `folder`, the agent of a session proposes `probe-acp.mjs` as an agent of their own, and the person
 * approves what the review shows, as in the app's window (features/agents). Answers the approved agent's id.
 */
async function approvedAcpAgent(project: string) {
  for (const name of readdirSync(home)) if (name.startsWith('probe')) rmSync(join(home, name))
  probed = 0
  // The person approves an installed program, not a launcher such as node with a script.
  const command = join(home, 'bin', 'probe-acp')
  writeFileSync(command, `#!/bin/sh\nexec '${process.execPath}' '${acpAgent}' "$@"\n`, { mode: 0o755 })
  const profile = { version: 1, name: 'Probe', protocol: 'acp', command, nexusTools: { enabled: true, groups: ['memory'] } }
  writeFileSync(join(home, 'acp-profile.json'), JSON.stringify(profile))
  const { row } = await call('createSession', { project, text: 'set up my own agent', agent: 'claude', provider: 'subscription:claude:own', worktree: false })
  await until('the proposal', () => probes().some((one) => one.n === 0), 60_000)
  const { proposed } = probes().find((one) => one.n === 0) as { proposed?: string }
  assert.match(proposed ?? '', /pending/, `the proposal does not wait for the person: ${proposed}`)
  let request: string | undefined
  await until('the request of the proposal', async () => (request = (await call('getSession', { session: row.id })).requests?.find(({ kind }) => kind === 'customAgent')?.id))
  const review = await call('reviewCustomAgent', { request: request! })
  assert.ok(review.review, `the review shows a problem: ${review.problem}`)
  const { agent } = await call('approveCustomAgent', { review: review.review })
  rmSync(join(home, 'acp-profile.json'))
  const ended = turnEnded(row.id)
  writeFileSync(join(home, 'probe-end'), '')
  await ended
  return agent
}

const bakery = token('ada', 'bakery')
const steps: Record<string, () => Promise<void>> = {
  'an agent keeps its tools while its person is in another organization, and when they come back': async () => {
    await signIn(bakery)
    const session = await working()
    works(await probe(), 'in its own organization')

    const away = await move(token('ada', 'library'))
    assert.deepEqual(away.filter((state) => state !== 'ready'), [], `the switch showed the windows ${away.join(' → ')}`)
    assert.ok(!(await sees()).includes(session), 'the other organization shows the session')
    works(await probe(), 'while the person is in another organization')

    // The app takes the sign-in of before again (src/host/auth.ts `switchOrg`).
    await move(bakery)
    assert.ok((await sees()).includes(session), 'the session is not back in its organization')
    works(await probe(), 'back in its own organization')

    // Gateway made a new token for the way back, as for an app that kept none.
    await move(token('ada', 'library'))
    await move(token('ada', 'bakery'))
    works(await probe(), 'back with a new sign-in')

    const ended = turnEnded(session)
    writeFileSync(join(home, 'probe-end'), '')
    await ended
  },
  'the organization left says that its agent runs, as the menus read it, and nothing once it ended': async () => {
    await signIn(token('ada', 'bakery'))
    await working()
    await move(token('ada', 'library'))
    // What the person and organization menus show (src/host/rpc/index.ts `local.liveRuns`).
    assert.deepEqual(await app.liveRuns(), { bakery: 1 })

    // Its turn ends. The window shows another organization, so it cannot watch the session.
    writeFileSync(join(home, 'probe-end'), '')
    await until('the organization left shows no agent at work', async () => !(await app.liveRuns()).bakery, 60_000)
  },
  'a run in the organization left acts in its own: its cloud child, its schedule and its hand-off are filed there, with its own sign-in': async () => {
    await signIn(token('ada', 'bakery'))
    // A subsession starts without a card for the person to answer.
    await call('updateEngineSettings', { subsessions: { firstStart: 'new' } })
    await working()
    await move(token('ada', 'library'))
    const asked = (what: string, answer: Awaited<ReturnType<typeof probe>>) => assert.ok(!answer.refused && answer.app === 200, `${what} was refused: ${JSON.stringify(answer.answer)}`)
    /** The organizations of the sign-ins the engine sent `method path` with, since request `from`. */
    const since = (from: number, method: string, path: RegExp) =>
      heard
        .slice(from)
        .filter((one) => !one.app && one.method === method && path.test(one.path))
        .map((one) => tokens.get(one.token)!.org)

    let from = heard.length
    const child = await probe({ tool: 'start_session', arguments: { agent: 'claude', prompt: 'Bake the bread in the cloud', title: 'Cloud bread', location: 'cloud' } })
    asked('a cloud subsession', child)
    const id = (child.answer as { session_id: string }).session_id
    assert.deepEqual(since(from, 'POST', /^\/v1\/sessions$/), ['bakery'], 'the cloud subsession did not go to Gateway with its own organization’s sign-in')
    assert.equal(cloud.get(id)?.org, 'bakery', 'Gateway filed the cloud subsession in another organization')

    from = heard.length
    const listed = await probe({ tool: 'list_sessions', arguments: {} })
    asked('the list of its subsessions', listed)
    assert.match(JSON.stringify(listed.answer), new RegExp(id), 'the cloud subsession is not in its list')
    assert.deepEqual([...new Set(since(from, 'GET', /^\/v1\/sessions\/cs_/))], ['bakery'], 'the cloud subsession was read with another sign-in')

    const scheduled = await probe({ tool: 'schedule_session', arguments: { prompt: 'Bake again tomorrow', title: 'Daily bread', every_minutes: 1440 } })
    asked('a schedule', scheduled)
    const schedule = (scheduled.answer as { id: string }).id
    const kept = await probe({ tool: 'list_schedules', arguments: {} })
    asked('the list of schedules', kept)
    assert.match(JSON.stringify(kept.answer), new RegExp(schedule), 'the schedule is not on its project')
    assert.ok(!(await call('listSchedules', {})).schedules.some((one) => JSON.stringify(one).includes(schedule)), 'the organization shown has the schedule')

    // What changes the app the person sees now waits for them to come back.
    const action = await probe({ tool: 'do_app_action', arguments: { id: 'session.rename', args: { title: 'Bread' } } })
    assert.ok(action.refused, `an app action ran in the organization shown: ${JSON.stringify(action.answer)}`)
    assert.match(JSON.stringify(action.answer), /switched/i, `the refusal does not say why: ${JSON.stringify(action.answer)}`)

    from = heard.length
    const handed = await probe({ tool: 'handoff_session', arguments: { agent: 'claude', prompt: 'Go on with the bread' } })
    asked('a hand-off', handed)
    const next = (handed.answer as { session_id: string }).session_id
    // Its turn ends, and the new session starts on the sign-in of its organization.
    writeFileSync(join(home, 'probe-end'), '')
    await until('the new session starts', () => since(from, 'POST', /^\/v1\/agents\/sessions$/).length > 0, 60_000)
    assert.deepEqual([...new Set(since(from, 'POST', /^\/v1\/agents\/sessions$/))], ['bakery'], 'the hand-off started with another sign-in')
    // The new session's agent is the same made-up one: it starts its tools once, then ends at `probe-end`, before the next step.
    await until('the new session’s agent starts its tools', () => probes().filter((one) => one.n === 0).length > 1, 60_000)
    const started = probes().filter((one) => one.n === 0)[1]!
    assert.match(started.terminal ?? '', /sleep 600/, `the new session has no tools in its organization: ${JSON.stringify(started)}`)
    assert.ok(!(await sees()).includes(next), 'the organization shown has the new session')

    await move(token('ada', 'bakery'))
    let back: string[] = []
    await until('the new session in its organization', async () => (back = await sees()).includes(next), 15_000).catch((error: Error) =>
      Promise.reject(new Error(`${error.message}: ${next} is not in ${JSON.stringify(back)}`)),
    )
    assert.ok((await call('listSchedules', {})).schedules.some((one) => JSON.stringify(one).includes(schedule)), 'the schedule is not in its organization')
  },
  "an agent of the person's own keeps running and keeps its tools across a switch away and back, and stops for another person": async () => {
    const own = token('ada', 'bakery')
    await signIn(own)
    const folder = join(home, `workshop-${Date.now()}`)
    await mkdir(folder)
    const { project } = await call('addProject', { folder, picked: true })
    const agent = await approvedAcpAgent(project.id)
    const before = acpAgents()
    const { session } = await call('startCustomAgent', { agent, project: project.id, text: 'work with the tools' })
    await until('the agent of the person\'s own starts its tools', () => acpProbes(folder).some((one) => one.n === 0), 60_000)
    acpWorks(acpProbes(folder).find((one) => one.n === 0)!, session, 'at its start')
    acpWorks(await acpProbe(folder, 1), session, 'in its own organization')

    const away = await move(token('ada', 'library'))
    assert.deepEqual(away.filter((state) => state !== 'ready'), [], `the switch showed the windows ${away.join(' → ')}`)
    acpWorks(await acpProbe(folder, 2), session, 'while the person is in another organization')
    assert.equal(acpAgents(), before + 1, 'the agent of the person\'s own stopped')

    await move(own)
    acpWorks(await acpProbe(folder, 3), session, 'back in its own organization')
    await move(token('ada', 'library'))
    await move(token('ada', 'bakery'))
    acpWorks(await acpProbe(folder, 4), session, 'back with a new sign-in')
    assert.equal(acpAgents(), before + 1, 'the agent of the person\'s own stopped')

    await signIn(token('bob', 'bakery'))
    await until('the agent of the one before stops', () => acpAgents() === before, 30_000)
  },
  'another person: the agents of the one before stop, and nothing of theirs works on': async () => {
    await signIn(token('ada', 'bakery'))
    const before = agents()
    await working()
    assert.equal(agents(), before + 1)
    await signIn(token('bob', 'bakery'))
    await until('the agent of the one before stops', () => agents() === 0, 30_000)
  },
  'session sync goes on in each organization of the person, and the work of each reaches Gateway whole': async () => {
    // As the app does: after each sign-in of the engine, it hands over this computer's device key (src/host/remote.ts).
    app.signedIn = new Remote(auth, app).signedIn
    const watches: { end(): void }[] = []
    try {
      const own = token('ada', 'bakery')
      await signIn(own)
      await syncsAs(own)
      const session = await working()
      works(await probe(), 'with session sync on')
      await until('the session syncs in its organization', () => threadsOf('bakery', 'ada').length === 1)

      // The app's read of the device list fails during the switch, so it cannot hand the device key over again
      // (src/host/remote.ts reads the list first). Session sync must not wait for it.
      devicesDown = true
      const library = token('ada', 'library')
      await move(library)
      await syncsAs(library)
      const greeted = followed(await greeting())
      watches.push(greeted)
      await until('the short turn ends', () => greeted.ended)
      await whole('the session of the other organization reaches Gateway whole', 'library', greeted)
      // The agent of the first organization works on meanwhile.
      works(await probe(), 'while session sync works in the other organization')
      greeted.end()

      devicesDown = false
      await move(own)
      works(await probe(), 'back in its own organization')
      const work = followed(session)
      watches.push(work)
      writeFileSync(join(home, 'probe-end'), '')
      await until('the turn ends', () => work.ended, 60_000)
      // Every event: those of before the switch, of the time in the other organization, and of after.
      await whole('the work of the first organization reaches Gateway whole', 'bakery', work)
      work.end()
      // Each thread came from the sign-ins of its own organization only.
      for (const thread of new Set(synced.map((one) => one.thread))) {
        const from = new Set(synced.filter((one) => one.thread === thread).map((one) => `${one.person} in ${one.org}`))
        assert.equal(from.size, 1, `thread ${thread} was synced by ${[...from].join(', ')}`)
      }

      // Another person on the same engine: the device key was handed for the one before, and nothing of theirs syncs
      // with it. The app hands nothing here, as for a person it has no key for.
      app.signedIn = async () => {}
      const bob = token('bob', 'bakery')
      await move(bob)
      const told = followed(await greeting())
      watches.push(told)
      await until("the other person's short turn ends", () => told.ended)
      await wait(3_000)
      assert.ok(!heard.some((one) => one.token === bob.token && one.path === '/v1/devices' && !one.app), 'session sync went on for another person')
      assert.deepEqual(threadsOf('bakery', 'bob'), [], "the other person's session synced")
    } finally {
      for (const watch of watches) watch.end()
      app.signedIn = async () => {}
      devicesDown = false
    }
  },
}

const chosen = process.argv.slice(2)
let failed = 0
for (const [name, step] of Object.entries(steps)) {
  if (chosen.length && !chosen.some((words) => name.includes(words))) continue
  try {
    await step()
    console.log(`✓ ${name}`)
  } catch (error) {
    failed++
    console.error(`✗ ${name}\n${(error as Error).stack}`)
    console.error(`probes: ${JSON.stringify(probes(), null, 1).slice(0, 3_000)}`)
    // Its agent ends its turn: the next step counts its own.
    writeFileSync(join(home, 'probe-end'), '')
    await wait(1_000)
  }
}
page.close()
app.stop()
if (failed && existsSync(join(home, 'nexus', 'service.log'))) console.error(readFileSync(join(home, 'nexus', 'service.log'), 'utf8').slice(-4_000))
server.close()
await remove().catch(() => {})
process.exit(failed ? 1 : 0)
