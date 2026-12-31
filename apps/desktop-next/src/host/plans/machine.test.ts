import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import type { IncomingHttpHeaders } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, beforeEach, expect, it, vi } from 'vitest'
import { type WebSocket, WebSocketServer } from 'ws'
import type { PlansView } from '@shared/contract'
import { Gateway, GatewayError } from '@shared/gateway'

// This computer gives its Claude login to the session's own machine, and to nothing else.

const home = mkdtempSync(join(tmpdir(), 'nexus-machine-'))
for (const name of ['HOME', 'APPDATA', 'XDG_CONFIG_HOME', 'NEXUS_DESKTOP_DATA_DIR']) vi.stubEnv(name, home)
const said: string[] = []
vi.mock('../log', () => ({ log: (...words: unknown[]) => said.push(JSON.stringify(words)), toMain: () => {} }))
const { Plans } = await import('./index')
const { memoryKeychain } = await import('./keychain')
const { PlanToken } = await import('@shared/planToken')
const { configDir } = await import('../paths')

const SECRET = ['sk-ant', 'oat01', 'test'.repeat(12)].join('-')
const MAX = { agent: 'claude', account: '', email: 'ana@acme.test', plan: 'Claude Max' }

/** Gateway's relay with a machine's service behind it. */
const calls: { path: string; headers: IncomingHttpHeaders; hello: unknown; call: string; args: Record<string, unknown> }[] = []
let report: unknown
const relay = new WebSocketServer({ port: 0, host: '127.0.0.1' })
await new Promise((resolve) => relay.once('listening', resolve))
relay.on('connection', (socket: WebSocket, request) => {
  let hello: unknown
  socket.on('message', (data) => {
    const frame = JSON.parse(String(data)) as { hello?: unknown; id: number; call: string; args: Record<string, unknown> }
    if (frame.hello) return (hello = frame.hello), socket.send(JSON.stringify({ hello: { version: 'x' } }))
    calls.push({ path: request.url!, headers: request.headers, hello, call: frame.call, args: frame.args })
    socket.send(JSON.stringify(report instanceof Error ? { id: frame.id, error: report.message } : { id: frame.id, ok: report }))
  })
})
const base = `http://127.0.0.1:${(relay.address() as { port: number }).port}`
afterAll(() => (relay.close(), rmSync(home, { recursive: true, force: true })))

let machine: Record<string, unknown> | undefined
let views: PlansView[]
beforeEach(() => {
  calls.length = said.length = 0
  views = []
  report = { agentEnv: 'written' }
  machine = { id: 'cm_1', sessionId: 'cs_1', state: 'ready', hostOnline: true, provider: 'boat' }
  rmSync(join(configDir(), 'plans.json'), { force: true })
})
async function connected(agent = 'claude', at = base) {
  const gateway = new Gateway({ base: at, token: 'nexus-token', client: 'test/1' })
  gateway.get = (async (path: string) => {
    if (path === '/v1/cloud/machines') return { machines: machine ? [{ id: 'cm_0', sessionId: 'cs_0', state: 'ready', hostOnline: true }, machine] : [] }
    throw new GatewayError('no', 404, null, null)
  }) as never
  const auth = { account: { gateway: at, user: 'u_ana', org: 'acme' }, gateway }
  const approve = () => ({ ended: Promise.resolve({ kind: 'approved' as const, token: PlanToken.of(SECRET)! }), cancel() {} })
  const plans = new Plans(auth as never, (view) => views.push(structuredClone(view)), { keys: memoryKeychain(), program: async () => '/claude', approve, every: 5 })
  await plans.settle()
  await plans.approve({ ...MAX, agent })
  await soon(() => expect(plans.view.approvals).toHaveLength(1))
  return { plans, auth, id: plans.view.approvals[0]!.id }
}
/** A busy computer takes longer. */
const soon = (what: () => unknown) => vi.waitFor(what, 15_000)
vi.setConfig({ testTimeout: 40_000 })
const quiet = () => new Promise((resolve) => setTimeout(resolve, 60))

it('the machine gets the token once it is up, and nothing else shows it', async () => {
  machine = undefined
  const { plans, id } = await connected()
  await plans.runs('cs_1', id)
  expect(plans.view.machines).toEqual({ cs_1: { state: 'waiting', agent: 'claude' } })
  machine = { id: 'cm_1', sessionId: 'cs_1', state: 'starting', hostOnline: false }
  await quiet()
  expect(calls).toEqual([])
  Object.assign(machine, { state: 'ready', hostOnline: true })
  await soon(() => expect(plans.view.machines?.cs_1?.state).toBe('given'))
  expect(calls).toMatchObject([{ path: '/v1/cloud/machines/cm_1/connect', headers: { authorization: 'Bearer nexus-token' }, hello: { token: '', protocol: 1 }, call: 'host_provision' }])
  // What the setup does not name, the machine removes.
  expect(calls[0]!.args).toMatchObject({ agentEnv: `CLAUDE_CODE_OAUTH_TOKEN=${SECRET}\n`, github: null, gitCredential: true, mcp: expect.stringContaining('"browser"'), instructions: expect.stringContaining('# You are on a Nexus cloud machine') })
  const seen = JSON.stringify([views, said, plans.view]) + (existsSync(join(configDir(), 'plans.json')) ? readFileSync(join(configDir(), 'plans.json'), 'utf8') : '')
  expect(seen).not.toMatch(/sk-ant|oat01/)
  // Opened again it has it already. After a sleep it gets it again.
  await plans.give('cs_1')
  await quiet()
  expect(calls).toHaveLength(1)
  await plans.give('cs_1', true)
  await soon(() => expect(calls).toHaveLength(2))
})
it.each([
  ['a server of the person’s', { provider: 'own' }],
  ['a bot’s machine', { managedBy: { bot: 'bot_1' } }],
  ['a machine that sleeps', { state: 'sleeping', hostOnline: false }],
  ['another session’s machine', { sessionId: 'cs_2' }],
])('nothing goes to %s', async (_, more) => {
  Object.assign(machine!, more)
  const { plans, id } = await connected()
  await plans.runs('cs_1', id)
  await quiet()
  expect(calls).toEqual([])
  await plans.signedOut()
})
it('nothing goes for a session that was not started on this plan, after a sign-out, or to an address without encryption', async () => {
  const { plans, id } = await connected()
  await plans.give('cs_1')
  await expect(plans.runs('cs_1', 'c_gone')).rejects.toThrow('no longer connected')
  await quiet()
  machine!.hostOnline = false
  await plans.runs('cs_1', id)
  await plans.signedOut()
  machine!.hostOnline = true
  await quiet()
  expect(plans.view.machines).toBeUndefined()
  const open = await connected('claude', 'http://nexus.test')
  await open.plans.runs('cs_1', open.id)
  await soon(() => expect(open.plans.view.machines?.cs_1?.state).toBe('failed'))
  expect(calls).toEqual([])
})
it('says when the machine did not take it, without the machine’s words, and tries again', async () => {
  report = new Error(`cannot write ${SECRET}`)
  const { plans, id } = await connected()
  await plans.runs('cs_1', id)
  await soon(() => expect(plans.view.machines?.cs_1?.state).toBe('failed'))
  expect(JSON.stringify([views, said])).not.toMatch(/sk-ant|cannot write/)
  report = { agentEnv: 'written' }
  await plans.give('cs_1')
  await soon(() => expect(plans.view.machines?.cs_1?.state).toBe('given'))
})
it('ChatGPT gives no login away: the machine asks for a code', async () => {
  const { plans, id } = await connected('codex')
  await plans.runs('cs_1', id)
  await soon(() => expect(plans.view.machines?.cs_1).toEqual({ state: 'code', agent: 'codex', machine: 'cm_1' }))
  expect(calls).toEqual([])
})

/** The server takes sealed logins: what its two calls answer and got. */
function sealing(auth: { gateway: Gateway }, answer: () => unknown) {
  const got: { path: string; body: unknown }[] = []
  const get = auth.gateway.get.bind(auth.gateway)
  auth.gateway.get = (async (path: string) => (path.startsWith('/v1/plan-logins') ? { makers: [{ maker: 'claude', offer: 'on' }], logins: [] } : path.endsWith('/plan-login/machine') ? answer() : path.endsWith('/plan-login') ? { loginId: 'device', canChange: false } : get(path))) as never
  auth.gateway.forSecret = () => ({ post: async (path: string, body: unknown) => void got.push({ path, body }) }) as never
  return got
}
/** Bob's public half in RFC 7748, section 6.1: no secret. */
const RFC_7748_BOB = '3p7bfXt9wbTTW2HC7OQ1' + 'Nz-DQ8hbeGdNrfx-FG-IK08'
const KEY = { machine: 'cm_1', key: RFC_7748_BOB, wanted: true }
it('a server that takes sealed logins gets one that it cannot read, also for a session of another device, and never the older way', async () => {
  const { plans, auth, id } = await connected()
  const got = sealing(auth, () => KEY)
  await plans.readAgain()
  await plans.give('cs_1')
  await soon(() => expect(plans.view.machines?.cs_1?.state).toBe('given'))
  expect(got).toEqual([{ path: '/v1/sessions/cs_1/plan-login/machine', body: { sealed: expect.stringMatching(/^[\w-]+$/) } }])
  expect(JSON.stringify([got, views, said])).not.toMatch(/sk-ant|oat01/)
  await plans.runs('cs_1', id)
  await soon(() => expect(got).toHaveLength(2))
  expect(calls).toEqual([])
})
it('a session that works again while its machine still sleeps gets it once the machine is up, with no page of it open', async () => {
  const { plans, auth } = await connected()
  const got = sealing(auth, () => KEY)
  await plans.readAgain()
  Object.assign(machine!, { state: 'sleeping', hostOnline: false })
  // Two windows ask.
  await Promise.all([plans.give('cs_1', true), plans.give('cs_1', true)])
  await quiet()
  expect(got).toEqual([])
  Object.assign(machine!, { state: 'ready', hostOnline: true })
  await soon(() => expect(got).toHaveLength(1))
  await quiet()
  expect(got).toHaveLength(1)
})
it.each([
  ['goes to one that starts again', () => KEY, [{ path: '/v1/sessions/cs_1/plan-login/machine', body: { sealed: expect.any(String) } }], { state: 'given', agent: 'claude', machine: 'cm_1' }],
  ['goes nowhere once it wants none', () => ({ ...KEY, wanted: false }), [], undefined],
  [
    'goes nowhere once it ended',
    () => {
      throw new GatewayError('no', 409, 'session_ended', null)
    },
    [],
    undefined,
  ],
])('while a stop is on its way to the machine the login waits, says nothing, and %s', async (_, after, sent, end) => {
  const { plans, auth } = await connected()
  // More often than it tries again after an error.
  let asked = 0
  const got = sealing(auth, () => {
    if (++asked <= 8) throw new GatewayError('The session is stopping.', 409, 'session_stopping', null, 20)
    return after()
  })
  await plans.readAgain()
  views.length = 0
  await plans.give('cs_1')
  await soon(() => expect(asked).toBe(9))
  expect(views.flatMap(({ machines }) => Object.values(machines ?? {})).filter(({ state }) => state !== 'given')).toEqual([])
  await soon(() => expect([got, plans.view.machines?.cs_1]).toEqual([sent, end]))
})
it('a session of none of the person’s plans is told nothing, and gets nothing', async () => {
  const { plans, auth } = await connected()
  const got = sealing(auth, () => {
    throw new GatewayError('no', 404, 'no_plan_login', null)
  })
  await plans.readAgain()
  await plans.give('cs_1')
  await quiet()
  expect([got, calls, plans.view.machines]).toEqual([[], [], undefined])
})
it('while the server does not say which way it takes, nothing goes', async () => {
  const { plans, auth, id } = await connected()
  auth.gateway.get = (async () => {
    throw new GatewayError('no', 503, null, null)
  }) as never
  await plans.readAgain()
  await plans.runs('cs_1', id)
  await quiet()
  expect(calls).toEqual([])
})
