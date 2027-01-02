import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, beforeEach, expect, it, vi } from 'vitest'
import { GatewayError } from '@shared/gateway'
import type { AgentStatus } from '@shared/nexus-kit/protocol/types'
import type { PlanApproval } from '@shared/contract'

// The person's bots on their Claude plan: the app asks for their runs, and gives each run's machine the login.

const home = mkdtempSync(join(tmpdir(), 'nexus-bots-'))
for (const name of ['HOME', 'APPDATA', 'XDG_CONFIG_HOME', 'NEXUS_DESKTOP_DATA_DIR']) vi.stubEnv(name, home)
afterAll(() => rmSync(home, { recursive: true, force: true }))
vi.mock('../log', () => ({ log: () => {}, toMain: () => {} }))
const { Plans } = await import('./index')
const { accountFor } = await import('./bots')
const { memoryKeychain } = await import('./keychain')
const { PlanToken } = await import('@shared/planToken')
const { configDir } = await import('../paths')
const { readKept, writeKept } = await import('./kept')

const SECRET = ['sk-ant', 'oat01', 'test'.repeat(12)].join('-')
const HOUR = 3_600_000
const limit = (usedPercent: number, inHours: number) => ({ label: 'Weekly', usedPercent, resetsAt: new Date(Date.now() + inHours * HOUR).toISOString() })
const claude = (accounts: object[], more: object = {}) => ({ agent: 'claude', name: 'Claude Code', checkedAt: new Date().toISOString(), accounts, ...more }) as unknown as AgentStatus

let bots: Record<string, unknown>[]
let runs: Record<string, unknown>[]
let answers: (object | Error)[]
let asked: { body: Record<string, unknown>; key: string }[]
let reads: string[]
let given: string[]
let logins: object | undefined
/** What a read of the sign-ins answers. Undefined: the server has no such call. */
let signIns: Error | undefined
beforeEach(() => {
  signIns = undefined
  bots = [{ id: 'bot_1', agent: 'claude-code', ownerKind: 'person', pays: 'plan', runsOn: 'cloud' }]
  runs = []
  answers = []
  asked = []
  reads = []
  given = []
  logins = undefined
  rmSync(join(configDir(), 'plans.json'), { force: true })
})
const started = (session: string) => ({ run: { id: 'brun_1', botId: 'bot_1' }, sessionId: session, machineId: session.replace('cs_', 'cm_') })
async function app({ connected = true, agents = [] as AgentStatus[], keys = memoryKeychain() } = {}) {
  const gateway = {
    get: async (path: string) => {
      reads.push(path)
      if (path.startsWith('/v1/plan-logins') && logins) {
        if (logins instanceof Error) throw logins
        return logins
      }
      if (path.startsWith('/v1/bots/plan/sign-ins') && signIns) throw signIns
      if (path === '/v1/bots') return { bots }
      if (path.includes('/runs')) return { runs }
      if (path === '/v1/cloud/machines') return { machines: ['cs_1', 'cs_2', 'cs_3'].map((id) => ({ id: id.replace('cs_', 'cm_'), sessionId: id, state: 'ready', hostOnline: true })) }
      throw new GatewayError('no', 404, null, null)
    },
    shared: (path: string): Promise<unknown> => gateway.get(path),
    delete: () => Promise.reject(new GatewayError('no such login', 404, 'not_found', null)),
    post: async (path: string, body: Record<string, unknown>, headers: Record<string, string>) => {
      expect(path).toBe('/v1/bots/plan/claim')
      asked.push({ body, key: headers['Idempotency-Key']! })
      const answer = answers.shift() ?? null
      if (answer instanceof Error) throw answer
      return answer
    },
  }
  const auth = { account: { gateway: 'https://a.test', user: 'u_ana', org: 'acme' } as Record<string, string> | null, gateway }
  const plans = new Plans(auth as never, () => {}, {
    keys,
    program: async () => '/claude',
    approve: () => ({ ended: Promise.resolve({ kind: 'approved' as const, token: PlanToken.of(SECRET)! }), cancel() {} }),
    every: 2,
    give: async (_, machine) => given.push(machine) > 0,
    agents: async () => agents,
  })
  await plans.settle()
  if (connected) {
    await plans.approve({ agent: 'claude', account: '', email: 'ana@acme.test', plan: 'Claude Max' })
    await vi.waitFor(() => expect(plans.view.approvals).toHaveLength(1))
  }
  return { plans, auth, keys }
}

it('asks for nothing before the person chose the plan for a bot, so the server goes on with the budget', async () => {
  const { plans } = await app()
  runs = [{ id: 'r', status: 'queued' }]
  expect(plans.view.bots).toBe(true)
  await plans.bots.look()
  await plans.bots.start(false)
  expect(asked).toEqual([])
})
it('once chosen, starts each run that waits and gives its machine the login, which goes nowhere else', async () => {
  const { plans } = await app()
  answers = [started('cs_1'), started('cs_2')]
  await plans.bots.start(true)
  await vi.waitFor(() => expect(given.sort()).toEqual(['cm_1', 'cm_2']))
  expect(asked).toHaveLength(3)
  expect(asked[0]!.body).toEqual({ computerId: expect.any(String), agents: ['claude-code'] })
  expect(new Set(asked.map(({ key }) => key)).size).toBe(3)
  expect(new Set(asked.map(({ body }) => body.computerId)).size).toBe(1)
  expect(JSON.stringify([asked, plans.view]) + readFileSync(join(configDir(), 'plans.json'), 'utf8')).not.toMatch(/sk-ant|oat01/)
})
it('a run that waits for the computer already: the budget pays no more, so this app may start it', async () => {
  const { plans } = await app()
  runs = [{ id: 'r', status: 'queued', reason: { code: 'waiting_for_computer' } }]
  answers = [started('cs_1')]
  await plans.bots.look()
  await vi.waitFor(() => expect(given).toEqual(['cm_1']))
})
it('a read of the sign-ins that fails still lets the runs that wait be started', async () => {
  const { plans } = await app()
  signIns = new GatewayError('down', 503, 'unavailable', null)
  answers = [started('cs_1')]
  await plans.bots.start(true)
  expect(reads).toContain('/v1/bots/plan/sign-ins?nexusChats=true')
  await vi.waitFor(() => expect(given).toEqual(['cm_1']))
})
it('a claim without an answer is asked again with the same key, and a refused one with another', async () => {
  const { plans } = await app()
  answers = [new GatewayError('late', 0, null, null), started('cs_1'), new GatewayError('no', 403, 'forbidden', null)]
  await plans.bots.start(true)
  await plans.bots.look()
  await plans.bots.look()
  const keys = asked.map(({ key }) => key)
  expect(keys[1]).toBe(keys[0])
  expect(asked[1]!.body).toEqual(asked[0]!.body)
  expect(new Set(keys).size).toBe(3)
  await vi.waitFor(() => expect(given).toEqual(['cm_1']))
})
it('says when the plan is used up, and that nothing is connected', async () => {
  const until = limit(100, 5)
  const { plans } = await app({ agents: [claude([{ id: '', email: 'ana@acme.test', starts: true, limits: [limit(100, 2), until] }])] })
  await plans.bots.start(true)
  expect(asked[0]!.body.usedUpUntilMs).toBe(Date.parse(until.resetsAt))
  await plans.forget(plans.view.approvals[0]!.id)
  expect(plans.view.bots).toBeUndefined()
  await plans.bots.look()
  expect(asked[1]!.body.agents).toEqual([])
})
it('does not claim a Codex run with the computer’s Claude login', async () => {
  const { plans } = await app()
  bots = [{ id: 'bot_codex', agent: 'codex', ownerKind: 'person', pays: 'plan', runsOn: 'cloud' }]
  await plans.bots.start(true)
  expect(asked).toHaveLength(0)
})
it('leaves a server alone that starts no such runs, and asks nothing while no bot is on the plan', async () => {
  const { plans } = await app()
  answers = [new GatewayError('off', 503, 'bot_runs_off', null)]
  await plans.bots.start(true)
  await plans.bots.look()
  expect(asked).toHaveLength(1)
  const next = await app()
  bots = [{ id: 'bot_1', agent: 'claude-code', ownerKind: 'company', pays: 'plan', runsOn: 'cloud' }, { id: 'bot_2', agent: 'claude-code', ownerKind: 'person', pays: 'credits', runsOn: 'cloud' }]
  await next.plans.bots.start(true)
  expect(asked).toHaveLength(1)
})
it.each([
  ['has Claude on for sessions', () => ({ makers: [{ maker: 'claude', offer: 'on' }], logins: [] })],
  ['wants a new sign-in for the plans', () => new GatewayError('no', 403, 'sign_in_required', null)],
])('starts them the same on a server that %s, and gives the login again when the machine wakes', async (_, answer) => {
  const { plans } = await app()
  logins = answer()
  await plans.readAgain()
  // To an app that does not say it, the server is silent about Claude.
  expect(reads).toContain('/v1/plan-logins?bots=true')
  expect(plans.view.bots).toBe(true)
  answers = [started('cs_1')]
  await plans.bots.start(true)
  await vi.waitFor(() => expect(given).toEqual(['cm_1']))
  await plans.give('cs_1', true)
  await vi.waitFor(() => expect(given).toEqual(['cm_1', 'cm_1']))
  // The person's own session never gets it this way there.
  await plans.runs('cs_2', plans.view.approvals[0]!.id)
  await new Promise((resolve) => setTimeout(resolve, 20))
  expect(given).toEqual(['cm_1', 'cm_1'])
})
it.each(['off', 'organization'])('starts none where the server says %s', async (offer) => {
  const { plans } = await app()
  logins = { makers: [{ maker: 'claude', offer }], logins: [] }
  await plans.readAgain()
  expect(plans.view.bots).toBeUndefined()
  await plans.bots.start(true)
  expect(asked).toEqual([])
})
it('a run that came for somebody who left gets no login', async () => {
  const { plans, auth } = await app()
  answers = [started('cs_1')]
  const post = auth.gateway.post
  auth.gateway.post = async (...args) => {
    auth.account = { gateway: 'https://a.test', user: 'u_bo', org: 'acme' }
    return post(...args)
  }
  await plans.bots.start(true)
  await new Promise((resolve) => setTimeout(resolve, 40))
  expect(given).toEqual([])
})
it('after a restart, a machine that was coming up gets its login, and an old one does not', async () => {
  const { plans, keys } = await app()
  await plans.bots.start(true)
  const kept = readKept()
  const { id } = plans.view.approvals[0]!
  writeKept({ ...kept, sessions: { cs_1: id, cs_2: id }, claims: { cs_1: Date.now() - 60_000, cs_2: Date.now() - HOUR } })
  const again = await app({ connected: false, keys })
  await again.plans.bots.look()
  await vi.waitFor(() => expect(given).toEqual(['cm_1']))
})
it('somebody without a plan makes no call for bots', async () => {
  const { plans } = await app({ connected: false })
  reads = []
  await plans.bots.look()
  expect(reads).toEqual([])
})

it('a run takes the account that new sessions start on, and another one only where sessions switch', () => {
  const [one, two] = [{ id: 'c_1', agent: 'claude', account: '', kept: 'computer' }, { id: 'c_2', agent: 'claude', account: 'a_2', kept: 'computer' }] as PlanApproval[]
  const accounts = [{ id: '', limits: [limit(20, 5)] }, { id: 'a_2', starts: true, limits: [limit(100, 5)] }]
  const pick = (status?: AgentStatus, all = [one!, two!]) => accountFor(all, status, Date.now())
  expect(pick()).toEqual({ approval: one, until: undefined })
  expect(pick(claude(accounts))).toMatchObject({ approval: two, until: expect.any(Number) })
  expect(pick(claude(accounts, { switchesAccounts: true }))).toEqual({ approval: one, until: undefined })
  expect(pick(claude([{ ...accounts[0], skipped: true }, accounts[1]!], { switchesAccounts: true }))).toMatchObject({ approval: two })
  expect(pick(undefined, [])).toEqual({ approval: undefined, until: undefined })
})
