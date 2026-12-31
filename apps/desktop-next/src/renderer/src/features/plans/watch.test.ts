import { afterEach, expect, it, vi } from 'vitest'
import type { PlansView } from '@shared/contract'
import { useKept } from '@/models/cloudPlans'
import { type Known, useLists } from '@/models/sessions/lists'

// The app gives a cloud session its person's Claude plan from any page, not only from the session's own.

const { call, status } = vi.hoisted(() => ({ call: vi.fn(async (_method: string, _params?: unknown) => undefined), status: new Set<(now: { kind: string }) => void>() }))
const watch = () => ({ end() {} })
const cloud = { statusChanges: (tell: (now: { kind: string }) => void) => (status.add(tell), () => status.delete(tell)), watchSessions: watch, watchAccount: watch, watchProjects: watch, call: async () => undefined }
vi.mock('@/services/platform', async (real) => ({ ...(await real<object>()), call, on: () => () => {}, platform: () => ({ has: {} }) }))
vi.mock('@/services/core', async (real) => ({ ...(await real<object>()), core: () => cloud }))
const { watchWorking } = await import('./watch')
watchWorking()

const MINE = { approvals: [{ id: 'c_1', agent: 'claude', kept: 'computer' }], approving: [], offers: { claude: 'on' } } as unknown as PlansView
const see = (view: Partial<PlansView>) => useKept.setState({ view: { ...MINE, ...view } })
const works = (busy = true, more: object = {}, server = 'cloud') => useLists.setState({ sessions: new Map([['cs_1', { server, row: { id: 'cs_1', agent: 'claude', state: 'running', busy, ...more } } as unknown as Known]]) })
const given = () => call.mock.calls.filter(([method]) => method === 'plans.give').map(([, params]) => params)
const ONCE = [{ session: 'cs_1', woke: true }]
afterEach(() => {
  works(false)
  useKept.setState({ view: undefined })
  call.mockClear()
})

it('gives it once to a session that works, and again when it works after a rest', () => {
  see({})
  works()
  works(true, { title: 'Named' })
  expect(given()).toEqual(ONCE)
  works(false)
  works()
  expect(given()).toHaveLength(2)
})
it.each<[string, Partial<PlansView>]>([
  ['this device has no yes yet', { confirm: 'https://nexus.test/device' }],
  ['no plan is connected', { approvals: [] }],
  ['the server did not answer yet', { offers: {}, reading: true }],
])('waits while %s, and gives it as soon as it can', (_, before) => {
  see(before)
  works()
  expect(given()).toEqual([])
  see({})
  expect(given()).toEqual(ONCE)
  see({ approving: [] })
  expect(given()).toEqual(ONCE)
})
it.each<[string, object, string]>([
  ['a session on this computer', {}, 'local'],
  ['one that Nexus credits pay', { details: { provider: 'nexus' } }, 'cloud'],
  ['one on another agent', { agent: 'codex' }, 'cloud'],
])('gives nothing to %s', (_, more, server) => {
  see({})
  works(true, more, server)
  expect(given()).toEqual([])
})
it('gives it again after the connection was away: a machine can have slept and come back meanwhile', () => {
  see({})
  const tell = (kind: string) => status.forEach((one) => one({ kind }))
  tell('up')
  works()
  tell('up')
  expect(given()).toHaveLength(1)
  tell('offline')
  expect(given()).toHaveLength(1)
  tell('up')
  expect(given()).toHaveLength(2)
})

it('wakes the machine of a start that waited for the sign-in', () => {
  const woken = () => call.mock.calls.filter(([method]) => method === 'cloud.wake').map(([, params]) => params)
  const where = { kind: 'cloud', machine: 'cm_1' }
  see({ approvals: [] })
  works(true, { state: 'starting', openPrompts: 1, where })
  expect(woken()).toEqual([])
  // Asleep, it is not busy.
  works(false, { state: 'starting', openPrompts: 1, where })
  see({})
  expect([woken(), given()]).toEqual([[{ machine: 'cm_1' }], ONCE])
  works(false)
  // One that only starts is awake.
  works(true, { state: 'starting', openPrompts: 0, where })
  expect(woken()).toHaveLength(1)
})
