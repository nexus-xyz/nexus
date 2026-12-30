import { expect, it, vi } from 'vitest'
import { threadSession, threadTarget, turnBody, verifiedPlan } from './threadPlans'
import handlers from './rest/board'
import { GatewayError } from './gateway'
import { machineOf } from './planMachine'

const receipt = { root: 'm1', id: `cs_${'1'.repeat(40)}`, agent: 'codex' } as const
const own = { id: receipt.id, agent: receipt.agent, location: 'cloud', payer: 'plan', startedBy: { kind: 'room', id: receipt.root } }

it('only offers supported plans and sends no prompt or routing data from the window', () => {
  expect(threadTarget({ enabled: true, agent: 'codex' })).toBeNull()
  expect(threadTarget({ enabled: true, agent: 'codex', payer: 'nexus' })).toBeNull()
  expect(threadTarget({ enabled: true, agent: 'other', payer: 'plan' })).toBeNull()
  expect(threadTarget({ enabled: true, agent: 'claude', payer: 'plan', modelControls: true })).toEqual({ agent: 'claude', modelControls: true })
  const turn = { ...receipt, message: 'm2', prompt: 'ignored' }
  expect(turnBody(turn)).toEqual({ message: 'm2', agent: 'codex', payer: 'plan' })
  const choice = { model: null, effort: 'high' }
  expect(turnBody({ ...turn, choice, configured: true })).toEqual({ message: 'm2', agent: 'codex', payer: 'plan', choice, configured: true })
})

it('lets other readers see earlier answers without a starter receipt', () => {
  expect(threadSession({ root: 'm1', card: 'a1', cards: ['a1', 'a2'], working: ['a2'], pending: true }, 'm1')).toEqual({
    root: 'm1', id: null, cards: ['a1', 'a2'], working: ['a2'], pending: true,
  })
  expect(() => threadSession({ root: 'm1' }, 'm2')).toThrow()
})

it('checks Gateway before changing a model or signing in', async () => {
  expect(verifiedPlan(own, receipt)).toBe(true)
  for (const change of [{ id: 'other' }, { agent: 'claude' }, { payer: 'nexus' }, { location: 'local' }, { startedBy: null }, { startedBy: { kind: 'room', id: 'm2' } }, { startedBy: { kind: 'person', id: 'm1' } }])
    expect(verifiedPlan({ ...own, ...change }, receipt)).toBe(false)
  const get = vi.fn(async () => ({ ...own, machine: { id: 'cm_1' } }))
  expect(await handlers['board.verifyPlan']!(receipt, { get } as never)).toEqual({ machine: 'cm_1', connected: false, ended: false })
  expect(await handlers['board.verifyPlan']!({ ...receipt, id: '../..' }, { get } as never)).toBeNull()
  expect(get).toHaveBeenCalledTimes(1)
})

it('finds an unlisted plan machine only by its matching session', async () => {
  const get = vi.fn(async (path: string) => ({ machines: path.endsWith('?includeChannelThreads=true')
    ? [{ id: 'match', sessionId: receipt.id, state: 'ready', hostOnline: true }] : [{ id: 'other', sessionId: 'cs_other' }] }))
  expect(await machineOf({ get } as never, receipt.id)).toMatchObject({ id: 'match', online: true })
})

it('keeps waiting on an older Gateway without the private lookup and propagates a refusal', async () => {
  const gateway = (status: number) => ({
    get: async (path: string) => {
      if (path === '/v1/cloud/machines') return { machines: [] }
      throw new GatewayError('unavailable', status, null, null)
    },
  })
  await expect(machineOf(gateway(404) as never, receipt.id)).resolves.toBeUndefined()
  await expect(machineOf(gateway(403) as never, receipt.id)).rejects.toMatchObject({ status: 403 })
})
