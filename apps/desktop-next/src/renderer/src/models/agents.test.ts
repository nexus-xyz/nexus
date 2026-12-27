import { beforeEach, expect, it, vi } from 'vitest'
import type { AgentStatus } from '@shared/nexus-kit/protocol/types'
import { accountPicked, startOn, useAgents } from './agents'

const ask = vi.hoisted(() => vi.fn<(server: string, call: string, args: object) => Promise<object>>())
vi.mock('./change', () => ({ ask }))
vi.mock('./notices', () => ({ failed: () => () => undefined }))

const agents = [{ agent: 'claude', name: 'Claude Code', install: { state: 'installed' }, accounts: [{ id: '', state: 'signedIn', starts: true }, { id: 'a_2', state: 'signedIn' }] }] as AgentStatus[]
const starts = () => useAgents.getState().agents![0]!.accounts!.find((one) => one.starts)?.id

beforeEach(() => void (ask.mockReset(), useAgents.setState({ agents })))

it('shows the picked account at once, and a start waits until the engine kept it', async () => {
  let kept = () => {}
  ask.mockReturnValue(new Promise((done) => (kept = () => done({}))))
  startOn('claude', 'a_2')
  expect(starts()).toBe('a_2')
  expect(ask).toHaveBeenCalledWith('local', 'changeAgent', { agent: 'claude', change: { kind: 'startOn', account: 'a_2' } })
  const order: string[] = []
  const waits = accountPicked().then(() => order.push('start'))
  order.push('kept')
  kept()
  await waits
  expect(order).toEqual(['kept', 'start'])
})

it('starts nothing after a refused pick, because another account would pay', async () => {
  ask.mockRejectedValue(new Error('no'))
  startOn('claude', 'a_2')
  await expect(accountPicked()).rejects.toThrow('no')
  expect(starts()).toBe('')
  // The person saw why: the next start goes on the account that shows.
  await expect(accountPicked()).resolves.toBeUndefined()
})
