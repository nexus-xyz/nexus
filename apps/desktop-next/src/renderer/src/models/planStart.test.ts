import { afterAll, beforeEach, expect, it, vi } from 'vitest'

// A start that the server holds for another one goes again with a new key, once, and only if it can be in no session.

const server = vi.hoisted(() => ({ keys: [] as string[], sent: [] as unknown[], ran: [] as unknown[], made: 0, answers: [] as (() => Promise<{ session: string; before?: true }>)[] }))
vi.mock('@/services/core', () => ({ newKey: () => `k${++server.made}`, core: () => ({ call: async () => Promise.reject(new Error('later')) }) }))
vi.mock('@/services/platform', () => ({
  platform: () => ({ has: { localEngine: true } }),
  on: () => () => {},
  call: async (method: string, args: { key: string }) => {
    if (method === 'plans.runs') server.ran.push(args)
    if (method !== 'planStart.run') return undefined
    server.keys.push(args.key)
    server.sent.push(args)
    return (server.answers.shift() ?? (async () => ({ session: 'cs_1' })))()
  },
}))
const { createOnPlan } = await import('./sessions/create')
const { useKept } = await import('./cloudPlans')

const refused = (status: number, code: string) => () => Promise.reject(Object.assign(new Error(code), { status, code }))
const other = refused(409, 'plan_login_other_start')
const none = refused(409, 'plan_login_none_started')
const start = (text: string) => createOnPlan({ project: 'p', agent: 'claude', login: 'pln_1', text })
// No list ever brings the session here, and a start waits 15 s for one (`listed`). The clock jumps over that.
vi.useFakeTimers().setTimerTickMode('nextTimerAsync')
afterAll(() => void vi.useRealTimers())
beforeEach(() => {
  server.keys = []
  server.sent = []
  server.ran = []
  server.answers = []
})

it('sends the files with each try of the same start', async () => {
  server.answers = [other]
  expect(await createOnPlan({ project: 'p', agent: 'claude', login: 'pln_1', text: 'look', attachments: ['up_1'] })).toBe('cs_1')
  expect(server.sent).toMatchObject([{ attachments: ['up_1'] }, { attachments: ['up_1'] }])
})

it('sends it once more with a new key', async () => {
  server.answers = [other]
  expect(await start('one')).toBe('cs_1')
  expect(new Set(server.keys).size).toBe(2)
  // Not a third time.
  server.answers = [other, other]
  await expect(start('two')).rejects.toThrow('may have started already')
  expect(server.keys).toHaveLength(4)
})
it('tells the person when nobody knows what came of the first one', async () => {
  server.answers = [refused(0, 'unreachable'), other]
  await expect(start('three')).rejects.toThrow('unreachable')
  await expect(start('three')).rejects.toThrow('Look for it in the sidebar')
  expect(server.keys).toHaveLength(2)
  expect(server.keys[1]).toBe(server.keys[0])
  // They looked, and it is not there.
  expect(await start('three')).toBe('cs_1')
  expect(server.keys[2]).not.toBe(server.keys[0])
})
it('opens the session that the first start made, and starts nothing', async () => {
  server.answers = [async () => ({ session: 'cs_9', before: true })]
  expect(await start('four')).toBe('cs_9')
  expect(server.keys).toHaveLength(1)
})
it('sends it again with a new key when the server says that no session came of it, also after no answer', async () => {
  server.answers = [refused(0, 'unreachable'), none]
  await expect(start('five')).rejects.toThrow('unreachable')
  expect(await start('five')).toBe('cs_1')
  expect(new Set(server.keys).size).toBe(2)
  expect(server.keys).toHaveLength(3)
  // Once, and not for ever.
  server.keys = []
  server.answers = [none, none]
  await expect(start('six')).rejects.toThrow('may have started already')
  expect(server.keys).toHaveLength(2)
})
it('tells the server that this app gives the login, and keeps which account it is', async () => {
  useKept.setState({ view: { approvals: [], approving: [], offers: { claude: 'on' } } })
  const told: unknown[] = []
  await createOnPlan({ project: 'p', agent: 'claude', login: 'c_2', text: 'seven' }, undefined, (sent) => told.push(sent))
  useKept.setState({ view: undefined })
  expect(told).toMatchObject([{ args: { login: 'device' }, runsOn: 'c_2' }])
  expect(server.ran).toEqual([{ session: 'cs_1', approval: 'c_2' }])
})
