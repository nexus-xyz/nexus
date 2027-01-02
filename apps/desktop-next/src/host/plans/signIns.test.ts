import { beforeEach, expect, it, vi } from 'vitest'
import { GatewayError } from '@shared/gateway'

// A plan bot's conversation machine, each recent chat of a plan Nexus, and each plan worker get the login from this
// computer once. A hand-over that fails says why, once, and waits longer before each new try.

const said: [string, string][] = []
vi.mock('../log', () => ({ log: (level: string, message: string) => said.push([level, message]), toMain: () => {} }))
const { SignIns, entriesOf, FIRST_WAIT_MS, MOST_WAIT_MS } = await import('./signIns')
type Given = Awaited<ReturnType<ConstructorParameters<typeof SignIns>[0]['give']>>

let entries: object[]
let gets: string[]
let posts: { path: string; body: Record<string, unknown> }[]
let answers: Record<string, object | Error>
let given: { machine: string; account: string }[]
let gives: Given | Error
let now: number
/** The machines as Gateway reads them, by id. One not named here is up. */
let machines: Record<string, { state: string; hostOnline: boolean }>
beforeEach(() => {
  entries = []
  gets = []
  posts = []
  answers = {}
  given = []
  gives = 'given'
  now = 1_000_000
  machines = {}
  said.length = 0
})

const MACHINE = '/v1/cloud/machines/'
const gateway = {
  get: async (path: string) => {
    gets.push(path)
    if (path.startsWith(MACHINE)) return machines[path.slice(MACHINE.length)] ?? { state: 'ready', hostOnline: true }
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
  new SignIns(
    {
      account: () => account ?? undefined,
      give: async (machine, account) => {
        given.push({ machine, account })
        if (gives instanceof Error) throw gives
        return gives
      },
    },
    () => now,
  )

it('reserves a new bot its machine, gives it the login of the account the server names, and says so', async () => {
  entries = [{ kind: 'generation', botId: 'bot_1', machineId: null, accountId: null, enrolled: true }]
  answers['/v1/bots/bot_1/conversation/sign-in'] = { generation: 1, machineId: 'cm_1', accountId: 'apr_1' }
  expect(await signIns().look(gateway)).toEqual(['bot_1'])
  expect(gets).toEqual(['/v1/bots/plan/sign-ins?nexusChats=true', '/v1/cloud/machines/cm_1'])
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

it("signs in each chat of a plan Nexus by the chat's own session", async () => {
  entries = [
    { kind: 'chat', botId: 'bot_nx', botSessionId: 'bss_a', enrolled: false },
    { kind: 'chat', botId: 'bot_nx', botSessionId: 'bss_b', generation: 3, machineId: 'cm_b', accountId: 'apr_1', enrolled: false },
  ]
  answers['/v1/bots/bot_nx/conversation/sign-in'] = { generation: 1, machineId: 'cm_a', accountId: 'apr_1' }
  expect(await signIns().look(gateway)).toEqual(['bss_a', 'bss_b'])
  expect(given).toEqual([
    { machine: 'cm_a', account: 'apr_1' },
    { machine: 'cm_b', account: 'apr_1' },
  ])
  expect(posts).toEqual([
    { path: '/v1/bots/bot_nx/conversation/sign-in', body: { accountId: 'apr_1', botSessionId: 'bss_a' } },
    { path: '/v1/bots/bot_nx/conversation/signed-in', body: { generation: 1, machineId: 'cm_a', accountId: 'apr_1', botSessionId: 'bss_a' } },
    { path: '/v1/bots/bot_nx/conversation/signed-in', body: { generation: 3, machineId: 'cm_b', accountId: 'apr_1', botSessionId: 'bss_b' } },
  ])
})

it('a machine that is still coming up is tried again after a wait, and the log says so once, at info', async () => {
  entries = [{ kind: 'generation', botId: 'bot_1', generation: 2, machineId: 'cm_2', accountId: 'apr_1' }]
  gives = new GatewayError('refused', 409, 'host_offline', null)
  const looks = signIns()
  expect(await looks.look(gateway)).toEqual([])
  expect(said).toEqual([['info', "a bot's machine did not get its plan: its machine is still coming up"]])
  // Within the wait, the next look leaves it alone.
  now += FIRST_WAIT_MS - 1
  await looks.look(gateway)
  expect(given).toHaveLength(1)
  now += 1
  await looks.look(gateway)
  expect(given).toHaveLength(2)
  expect(said).toHaveLength(1)
  expect(posts).toEqual([])
  gives = 'given'
  now += 2 * FIRST_WAIT_MS
  expect(await looks.look(gateway)).toEqual(['bot_1'])
  expect(said.at(-1)).toEqual(['info', "a bot's machine got its plan after all"])
})

it('wakes a reserved machine that fell asleep before it got the login, then signs it in once it is up', async () => {
  entries = [{ kind: 'generation', botId: 'bot_1', generation: 1, machineId: 'cm_1', accountId: 'apr_1', enrolled: true }]
  machines.cm_1 = { state: 'sleeping', hostOnline: false }
  const looks = signIns()
  expect(await looks.look(gateway)).toEqual([])
  expect(posts).toEqual([{ path: '/v1/cloud/machines/cm_1/wake', body: {} }])
  expect(given).toEqual([])
  expect(said).toEqual([['info', "a bot's machine did not get its plan: its machine is still coming up"]])
  machines.cm_1 = { state: 'ready', hostOnline: true }
  now += FIRST_WAIT_MS
  expect(await looks.look(gateway)).toEqual(['bot_1'])
  expect(given).toEqual([{ machine: 'cm_1', account: 'apr_1' }])
  expect(posts.at(-1)?.path).toEqual('/v1/bots/bot_1/conversation/signed-in')
})

it('a machine that keeps coming up is tried at every look, so it never waits long enough to fall asleep', async () => {
  entries = [{ kind: 'generation', botId: 'bot_1', generation: 1, machineId: 'cm_1', accountId: 'apr_1', enrolled: true }]
  machines.cm_1 = { state: 'ready', hostOnline: false }
  const looks = signIns()
  for (let time = 0; time < 6; time++) {
    const before = gets.length
    await looks.look(gateway)
    expect(gets.slice(before)).toContain('/v1/cloud/machines/cm_1')
    now += FIRST_WAIT_MS
  }
  expect(posts).toEqual([])
  expect(said).toHaveLength(1)
})

it('a machine that is gone gets nothing, and says so', async () => {
  entries = [{ kind: 'generation', botId: 'bot_1', generation: 1, machineId: 'cm_1', accountId: 'apr_1', enrolled: true }]
  machines.cm_1 = { state: 'gone', hostOnline: false }
  expect(await signIns().look(gateway)).toEqual([])
  expect(given).toEqual([])
  expect(posts).toEqual([])
  expect(said).toEqual([['warn', "a bot's machine did not get its plan: its machine is gone"]])
})

it('says why a hand-over failed, once for each new reason, and waits longer each time up to a limit', async () => {
  entries = [{ kind: 'generation', botId: 'bot_1', generation: 2, machineId: 'cm_2', accountId: 'apr_other' }]
  gives = 'no-token'
  const looks = signIns()
  const waits: number[] = []
  for (let time = 0; time < 8; time++) {
    const before = given.length
    const start = now
    while (given.length === before) {
      await looks.look(gateway)
      now += 1_000
    }
    waits.push(now - start)
  }
  expect(said).toEqual([['warn', "a bot's machine did not get its plan: the account the server names is not on this computer"]])
  // The first try is at once; each wait after it doubles, from one look to at most ten minutes.
  expect(waits[1]).toBeGreaterThanOrEqual(FIRST_WAIT_MS)
  expect(waits[2]).toBeGreaterThanOrEqual(2 * FIRST_WAIT_MS)
  expect(Math.max(...waits)).toBeLessThanOrEqual(MOST_WAIT_MS + 1_000)
  gives = 'not-kept'
  now += MOST_WAIT_MS
  await looks.look(gateway)
  expect(said.at(-1)).toEqual(['warn', "a bot's machine did not get its plan: the machine did not keep it"])
})

it('with no Claude plan on this computer, asks the server for nothing, and says so', async () => {
  entries = [{ kind: 'generation', botId: 'bot_1' }]
  expect(await signIns(null).look(gateway)).toEqual([])
  expect(posts).toEqual([])
  expect(said).toEqual([['warn', "a bot's machine did not get its plan: no Claude plan is kept on this computer"]])
})

it('a generation the bot replaced meanwhile is left for a later look', async () => {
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
  expect(entriesOf({ entries: [{ kind: 'worker', botId: 'bot_1' }, { kind: 'chat', botId: 'bot_1' }, { kind: 'other', botId: 'b' }, { kind: 'generation' }] })).toEqual([])
})
