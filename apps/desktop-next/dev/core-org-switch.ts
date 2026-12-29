import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { mkdir, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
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
const server = createServer((request, answer) => {
  const token = (request.headers.authorization ?? '').replace('Bearer ', '')
  const who = tokens.get(token)
  const json = (status: number, body: unknown) => answer.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(body))
  if (!who) return json(401, { error: { code: 'invalid_credential', message: 'No.' } })
  const says: Record<string, unknown> = {
    '/v1/tenants/me': { tenant: { id: `t_${who.org}`, slug: who.org }, user: { id: who.person } },
    '/v1/auth/whoami': { kind: 'person', userId: who.person },
    '/v1/orgs/settings': { agentSubscriptions: true },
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
const { Client } = await import('../src/shared/nexus-kit/protocol/client')
const { newIdempotencyKey } = await import('../src/shared/nexus-kit/idempotency-key')
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))
async function until(what: string, look: () => unknown, limit = 30_000) {
  for (const end = Date.now() + limit; !(await look()); await wait(50)) if (Date.now() > end) throw new Error(`${what}: not in ${limit / 1000} s`)
}

let who: ReturnType<typeof token> | null = null
const auth = { engineSignIn: () => who, get gateway() { return { base: gateway } }, goesWithout: false, get leftAccount() { return !who } } as unknown as Auth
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
  { client: { name: 'page', version: '0' }, tokens: async () => (await core.token()) ?? Promise.reject(new Error('Signed out.')) },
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
const probes = () => (existsSync(join(home, 'probes.jsonl')) ? readFileSync(join(home, 'probes.jsonl'), 'utf8').trim().split('\n').filter(Boolean).map((line) => JSON.parse(line) as { n: number; app?: number; terminals?: string; browser?: string; terminal?: string; servers?: string[]; error?: string }) : [])
let probed = 0
async function probe() {
  const n = ++probed
  writeFileSync(join(home, `probe-${n}`), '')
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
const agents = () => execFileSync('ps', ['-eo', 'args='], { encoding: 'utf8' }).split('\n').filter((line) => line.includes('probe-agent.mjs') && line.includes('--input-format')).length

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
  'another person: the agents of the one before stop, and nothing of theirs works on': async () => {
    await signIn(token('ada', 'bakery'))
    const before = agents()
    await working()
    assert.equal(agents(), before + 1)
    await signIn(token('bob', 'bakery'))
    await until('the agent of the one before stops', () => agents() === 0, 30_000)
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
