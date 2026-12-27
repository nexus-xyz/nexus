import { beforeEach, expect, it, vi } from 'vitest'
import type { PlansView } from '@shared/contract'
import type { AgentStatus } from '@shared/nexus-kit/protocol/types'

const signInAgent = vi.hoisted(() => vi.fn(async () => true))
const call = vi.hoisted(() => vi.fn(async (_method: string, _params?: unknown): Promise<unknown> => undefined))
vi.mock('@/services/platform', () => ({ call, platform: () => ({ has: { localEngine: true } }), on: vi.fn(() => () => {}) }))
vi.mock('./agents', async () => {
  const { create } = await import('zustand')
  return { useAgents: create(() => ({})), signInAgent, lookAtAgents: vi.fn(), continueSignIn: vi.fn() }
})
const auth = vi.hoisted(() => ({ none: false }))
vi.mock('./account', () => ({ goesWithout: () => auth.none, useStanding: () => (auth.none ? 'none' : 'signed-in'), useSignedIn: () => null, scopeKey: () => 'x', useAccount: { subscribe: () => () => {}, getState: () => ({}) } }))
const { useAgents } = await import('./agents')
const { offeredCloud, useCloudToo } = await import('./cloudPlans')
const { connectPlan, elsewhere, makersOf } = await import('./plans')

const status = (agent: string, rest: object = {}) => ({ agent, name: agent, plan: 'Claude', checkedAt: '2026-01-01T00:00:00Z', install: { state: 'installed' }, can: ['signIn', 'addAccount'], accounts: [{ id: '', state: 'signedOut' }], ...rest }) as AgentStatus
const ana = { id: '', state: 'signedIn', email: 'ana@acme.com', plan: 'Claude Max', starts: true }
const claude = status('claude', { accounts: [ana] })
const nothing: PlansView = { approvals: [], approving: [], offers: {} }
const kept = (...approvals: Partial<PlansView['approvals'][number]>[]): PlansView => ({ ...nothing, approvals: approvals.map((one, at) => ({ id: `c_${at}`, agent: 'claude', account: '', kept: 'server' as const, ...one })) })
beforeEach(() => {
  call.mockClear()
  signInAgent.mockClear()
  useAgents.setState({ agents: undefined })
})

it('knows whose sign-in is on this computer, and does not call it connected', () => {
  expect(makersOf([claude], nothing)![0]!.accounts).toEqual([{ id: '', email: 'ana@acme.com', plan: 'Claude Max', connected: false, starts: true }])
  expect(makersOf([claude], kept({ email: 'ANA@acme.com', account: 'a_7' }))![0]!.accounts).toMatchObject([{ id: '', connected: true }])
})
it('somebody else who signed in at the same place is not connected, and the plan that is stays in the list', () => {
  expect(makersOf([claude], kept({ email: 'bo@acme.com' }))![0]!.accounts).toMatchObject([{ email: 'ana@acme.com', connected: false }, { id: 'c_0', email: 'bo@acme.com', connected: true }])
})
it('one that is asked for by code is not connected without its sign-in here', () => {
  expect(makersOf([status('codex')], kept({ agent: 'codex', email: 'ana@acme.com', kept: 'nowhere' }))![0]!.accounts).toEqual([])
})
it('two accounts of one maker are two, and one that is there twice is one', () => {
  const all = [ana, { ...ana, id: 'a_1', starts: false }, { ...ana, id: 'a_2', email: 'ana@home.dev', starts: false }]
  const [maker] = makersOf([status('claude', { accounts: all })], kept({ email: 'ana@acme.com', account: 'a_1' }))!
  expect(maker!.accounts.map(({ email, connected }) => [email, connected])).toEqual([['ana@acme.com', true], ['ana@home.dev', false]])
})
it('says nothing until both looked, and nothing of agents without a plan', () => {
  expect(makersOf(undefined, nothing)).toBeUndefined()
  expect(makersOf([claude], undefined)).toBeUndefined()
  expect(makersOf([claude, status('codex', { checkedAt: null })], nothing)).toBeUndefined()
  expect(makersOf([claude, status('opencode', { plan: null })], nothing)!.map(({ agent }) => agent)).toEqual(['claude'])
})
it('connects the agent’s own sign-in first, a known one by its id, and then new ones, with a code where there is one', async () => {
  useAgents.setState({ agents: [status('codex', { can: ['signIn', 'deviceCode'] }), claude] })
  await connectPlan('codex')
  expect(signInAgent).toHaveBeenLastCalledWith('codex', { mode: 'deviceCode' })
  await connectPlan('claude')
  expect(signInAgent).toHaveBeenLastCalledWith('claude', { new: true })
  // One that is known, and signed out.
  await connectPlan('claude', { account: 'a_2' })
  expect(signInAgent).toHaveBeenLastCalledWith('claude', { account: 'a_2' })
})
it('a Claude that is signed in here needs only the approval', async () => {
  useAgents.setState({ agents: [claude] })
  expect(await connectPlan('claude', { account: '' })).toBe(true)
  expect(signInAgent).not.toHaveBeenCalled()
  expect(call).toHaveBeenLastCalledWith('plans.approve', { agent: 'claude', account: '', email: 'ana@acme.com', plan: 'Claude Max' })
})
it('a login that its maker ended, or that the server hands out no more, is not connected', () => {
  expect(makersOf([claude], kept({ email: 'ana@acme.com', idle: 'ended' }))![0]!.accounts).toMatchObject([{ connected: false, ended: true }])
  expect(makersOf([claude], kept({ email: 'ana@acme.com', idle: 'off' }))![0]!.accounts[0]).toMatchObject({ connected: false })
  expect(makersOf([claude], { ...nothing, reading: true })).toBeUndefined()
  // The server has plans off: here it runs as ever, and a login that is still there can only be disconnected.
  const off = makersOf([claude], { ...kept({ id: 'pln_1', email: 'bo@acme.com', kept: 'server', idle: 'off' }), offers: { claude: 'off' } })![0]!
  expect(off).toMatchObject({ onlyHere: true, accounts: [{ id: '', connected: true }, { id: 'pln_1', connected: false, off: true }] })
  expect(off.accounts[0]).not.toHaveProperty('off')
  expect(makersOf([claude], { ...nothing, offers: { claude: 'organization' } })![0]!.forbidden).toBe(true)
})
it('the approval follows a sign-in that ended well', () => {
  const at = (agent: string, state: string) => status(agent, { accounts: [ana], signIn: { id: `s_${agent}`, state, account: '' } })
  useAgents.setState({ agents: [at('claude', 'waiting'), at('codex', 'waiting')] })
  useAgents.setState({ agents: [at('claude', 'done'), at('codex', 'done')] })
  expect(call).toHaveBeenCalledWith('plans.approve', expect.objectContaining({ account: '', email: 'ana@acme.com' }))
  expect(call).toHaveBeenCalledWith('plans.approve', expect.objectContaining({ agent: 'codex', email: 'ana@acme.com' }))
  expect(makersOf([at('claude', 'done')], nothing, { then: { s_claude: true } })![0]!.connecting).toMatchObject({ state: 'starting' })
  // One that was over when this window opened began elsewhere.
  call.mockClear()
  useAgents.setState({ agents: undefined })
  useAgents.setState({ agents: [at('claude', 'done')] })
  expect(call).not.toHaveBeenCalledWith('plans.approve', expect.anything())
})
it('without an account the sign-in is all of it, and after one the cloud is offered once', async () => {
  auth.none = true
  const done = (state: string) => status('claude', { accounts: [state === 'done' ? ana : { id: '', state: 'signedOut' }], signIn: { id: 's_9', state, account: '' } })
  useAgents.setState({ agents: [done('waiting')] })
  useAgents.setState({ agents: [done('done')] })
  expect(call).not.toHaveBeenCalledWith('plans.approve', expect.anything())
  expect(makersOf([claude], nothing, {}, true)![0]!.accounts).toMatchObject([{ connected: true }])
  // It runs already: nothing to do.
  expect(await connectPlan('claude', { account: '' })).toBe(false)
  // They sign in to Nexus. The old sign-in brings no approval by itself.
  auth.none = false
  useAgents.setState({ agents: [done('done')] })
  expect(call).not.toHaveBeenCalledWith('plans.approve', expect.anything())
  expect(makersOf([claude], nothing)![0]!.accounts).toMatchObject([{ connected: false }])
  expect(useCloudToo.getState().agents).toEqual(['claude'])
  offeredCloud('claude')
  expect(useCloudToo.getState().agents).toEqual([])
})
it('with an account from the start nothing is offered: one Connect did both', async () => {
  useAgents.setState({ agents: [claude] })
  await connectPlan('claude', { account: '' })
  expect(call).toHaveBeenLastCalledWith('plans.approve', expect.objectContaining({ agent: 'claude' }))
  expect(useCloudToo.getState().agents).toEqual([])
})
it('a browser offers to connect only what the server takes', () => {
  const makers = (offers: PlansView['offers']) => makersOf(elsewhere({ ...nothing, offers }), { ...nothing, offers })!.map(({ agent, signsIn, missing }) => [agent, signsIn, missing])
  expect(makers({ claude: 'on' })).toEqual([['claude', true, false], ['codex', false, true]])
  // A server from before plan logins, and one that has them off.
  for (const offers of [{}, { claude: 'off', codex: 'off' }] as PlansView['offers'][]) expect(makers(offers)).toEqual([['claude', false, true], ['codex', false, true]])
})
