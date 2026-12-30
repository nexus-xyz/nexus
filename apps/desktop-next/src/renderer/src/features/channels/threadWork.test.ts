import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { resetScope } from '@/models/scope'
import { request } from './threadWork'

const { call, configure, remember, logins } = vi.hoisted(() => ({
  call: vi.fn(), configure: vi.fn(), remember: vi.fn(), logins: vi.fn(),
}))
vi.mock('@/services/platform', () => ({ call }))
vi.mock('@/models/change', () => ({ ask: configure }))
vi.mock('@/models/sessions/lists', () => ({ keepInThread: remember }))
vi.mock('@/models/cloudPlans', () => ({ plansNow: logins, cloudOf: (value: unknown) => value }))

const target = { agent: 'codex', modelControls: true }
const session = { id: 's1', root: 'r1', pending: false }
const choice = { model: 'codex', effort: 'high' }
const intent = { agent: 'codex', choice } as const
const plan = { ended: false, connected: true, machine: 'cm_1' }
const row = { id: session.id, agent: 'codex', where: { kind: 'cloud' }, ...choice }

beforeEach(() => vi.resetAllMocks())
afterEach(() => resetScope())

it('lets the service configure a new request exactly once', async () => {
  call.mockResolvedValueOnce(target).mockResolvedValueOnce({ session })
  expect(await request('r1', 'r1', intent)).toEqual({ session })
  expect(configure).not.toHaveBeenCalled()
  expect(call).toHaveBeenLastCalledWith('board.askNexus', { ...intent, root: 'r1', message: 'r1', configured: false })
})

it('verifies a change to an existing thread before the next turn', async () => {
  call.mockResolvedValueOnce(target).mockResolvedValueOnce(session).mockResolvedValueOnce(plan).mockResolvedValueOnce({ session })
  configure.mockResolvedValue({ row })
  expect(await request('r1', 'm2', intent)).toEqual({ session })
  expect(call).toHaveBeenNthCalledWith(3, 'board.verifyPlan', { root: 'r1', id: 's1', agent: 'codex' })
  expect(remember).toHaveBeenCalledWith('s1')
  expect(configure).toHaveBeenCalledWith('cloud', 'configureSession', { session: 's1', expectedAgent: 'codex', ...choice })
  expect(call).toHaveBeenLastCalledWith('board.askNexus', { ...intent, root: 'r1', message: 'm2', configured: true })
})

it.each([{ id: null }, { root: 'r2' }, { pending: true }])('never configures or starts a turn for %j', async (change) => {
  call.mockResolvedValueOnce(target).mockResolvedValueOnce({ ...session, ...change })
  expect(await request('r1', 'm2', intent)).toHaveProperty('refused')
  expect(call).toHaveBeenCalledTimes(2)
  expect(configure).not.toHaveBeenCalled()
})

it.each([null, { ...plan, ended: true }])('stops when the starter plan is missing or ended', async (answer) => {
  call.mockResolvedValueOnce(target).mockResolvedValueOnce(session).mockResolvedValueOnce(answer)
  expect(await request('r1', 'm2', intent)).toHaveProperty('refused')
  expect(call).toHaveBeenCalledTimes(3)
  expect(configure).not.toHaveBeenCalled()
})

it.each([{ id: 'elsewhere' }, { effort: 'low' }, { agent: 'claude' }, { where: { kind: 'local' } }])('requires confirmation of the right settings for %j', async (change) => {
  call.mockResolvedValueOnce(target).mockResolvedValueOnce(session).mockResolvedValueOnce(plan)
  configure.mockResolvedValue({ row: { ...row, ...change } })
  expect(await request('r1', 'm2', intent)).toHaveProperty('refused')
  expect(call).toHaveBeenCalledTimes(3)
})

it('drops a receipt when the workspace changes during verification', async () => {
  call.mockResolvedValueOnce(target).mockResolvedValueOnce(session).mockImplementationOnce(() => {
    resetScope()
    return plan
  })
  expect(await request('r1', 'm2', intent)).toHaveProperty('refused')
  expect(configure).not.toHaveBeenCalled()
  expect(remember).not.toHaveBeenCalled()
})

it('does not pick a plan for someone with more than one eligible account', async () => {
  const account = { agent: 'claude', kept: 'computer' }
  call.mockResolvedValueOnce({ ...target, agent: 'claude' })
  logins.mockResolvedValueOnce({ logins: [account, account] })
  expect(await request('r1', 'r1', { agent: 'claude' })).toHaveProperty('refused')
  expect(call).toHaveBeenCalledOnce()
})

it('gives a new Claude request its plan by itself, once its receipt is verified', async () => {
  const claude = { ...target, agent: 'claude' }
  logins.mockResolvedValue({ logins: [{ agent: 'claude', kept: 'computer' }] })
  const given = () => call.mock.calls.filter(([method]) => method === 'plans.give')
  call.mockResolvedValueOnce(claude).mockResolvedValueOnce({ session }).mockResolvedValueOnce({ ...plan, connected: false })
  expect(await request('r1', 'r1', { agent: 'claude' })).toEqual({ session })
  await vi.waitFor(() => expect(given()).toEqual([['plans.give', { session: 's1', woke: true }]]))
  expect(call).toHaveBeenCalledWith('board.verifyPlan', { root: 'r1', id: 's1', agent: 'claude' })
  // Not this person's own request: nothing goes.
  call.mockClear()
  call.mockResolvedValueOnce(claude).mockResolvedValueOnce({ session }).mockResolvedValueOnce(null)
  await request('r1', 'r1', { agent: 'claude' })
  await vi.waitFor(() => expect(call).toHaveBeenCalledTimes(3))
  await Promise.resolve()
  expect(given()).toEqual([])
})
