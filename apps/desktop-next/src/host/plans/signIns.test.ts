import { beforeEach, expect, it, vi } from 'vitest'
import { GatewayError } from '@shared/gateway'

// A plan bot's conversation machine, and each plan worker it starts, get the login from this computer once.

vi.mock('../log', () => ({ log: () => {}, toMain: () => {} }))
const { SignIns, entriesOf } = await import('./signIns')

let entries: object[]
let posts: { path: string; body: Record<string, unknown> }[]
let answers: Record<string, object | Error>
let given: { machine: string; account: string }[]
let keeps: boolean
beforeEach(() => {
  entries = []
  posts = []
  answers = {}
  given = []
  keeps = true
})

const gateway = {
  get: async (path: string) => {
    expect(path).toBe('/v1/bots/plan/sign-ins')
    return { entries, legacyWaiting: false }
  },
  post: async (path: string, body: Record<string, unknown>) => {
    posts.push({ path, body })
    const answer = answers[path] ?? {}
    if (answer instanceof Error) throw answer
    return answer
  },
} as never

const signIns = (account: string | null = 'apr_1') =>
  new SignIns({
    account: () => account ?? undefined,
    give: async (machine, account) => {
      given.push({ machine, account })
      return keeps
    },
  })

it('reserves a new bot its machine, gives it the login of the account the server names, and says so', async () => {
  entries = [{ kind: 'generation', botId: 'bot_1', machineId: null, accountId: null, enrolled: true }]
  answers['/v1/bots/bot_1/conversation/sign-in'] = { generation: 1, machineId: 'cm_1', accountId: 'apr_1' }
  expect(await signIns().look(gateway)).toEqual(['bot_1'])
  expect(given).toEqual([{ machine: 'cm_1', account: 'apr_1' }])
  expect(posts).toEqual([
    { path: '/v1/bots/bot_1/conversation/sign-in', body: { accountId: 'apr_1' } },
    { path: '/v1/bots/bot_1/conversation/signed-in', body: { generation: 1, machineId: 'cm_1', accountId: 'apr_1' } },
  ])
})

it('signs in a machine the server reserved already, without asking for another', async () => {
  entries = [{ kind: 'generation', botId: 'bot_1', generation: 2, machineId: 'cm_2', accountId: 'apr_9' }]
  await signIns().look(gateway)
  expect(given).toEqual([{ machine: 'cm_2', account: 'apr_9' }])
  expect(posts.map(({ path }) => path)).toEqual(['/v1/bots/bot_1/conversation/signed-in'])
})

it('a machine that is still coming up keeps nothing: nothing is acknowledged, and the next look tries again', async () => {
  entries = [{ kind: 'generation', botId: 'bot_1', generation: 2, machineId: 'cm_2', accountId: 'apr_1' }]
  keeps = false
  expect(await signIns().look(gateway)).toEqual([])
  expect(posts).toEqual([])
  keeps = true
  expect(await signIns().look(gateway)).toEqual(['bot_1'])
})

it('with no Claude plan on this computer, asks the server for nothing', async () => {
  entries = [{ kind: 'generation', botId: 'bot_1' }]
  expect(await signIns(null).look(gateway)).toEqual([])
  expect(posts).toEqual([])
})

it('a generation the bot replaced meanwhile is left for the next look', async () => {
  entries = [{ kind: 'generation', botId: 'bot_1', generation: 2, machineId: 'cm_2', accountId: 'apr_1' }]
  answers['/v1/bots/bot_1/conversation/signed-in'] = new GatewayError('stale', 409, 'stale_generation', null)
  expect(await signIns().look(gateway)).toEqual([])
})

it("signs in a plan worker on its reservation's machine and account", async () => {
  entries = [{ kind: 'worker', botId: 'bot_1', generation: 1, workerSessionId: 'cs_w', machineId: 'cm_w', accountId: 'apr_1', enrolled: true }]
  expect(await signIns().look(gateway)).toEqual(['cs_w'])
  expect(posts).toEqual([{ path: '/v1/bots/bot_1/workers/cs_w/signed-in', body: { machineId: 'cm_w', accountId: 'apr_1' } }])
})

it('an older server without the call asks for nothing', async () => {
  const old = { get: async () => Promise.reject(new GatewayError('no', 404, 'not_found', null)), post: gateway } as never
  expect(await signIns().look(old)).toEqual([])
})

it('drops entries it cannot act on', () => {
  expect(entriesOf({ entries: [{ kind: 'worker', botId: 'bot_1' }, { kind: 'other', botId: 'b' }, { kind: 'generation' }] })).toEqual([])
})
