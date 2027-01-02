import { beforeEach, expect, it, vi } from 'vitest'
import { GatewayError } from '@shared/gateway'
import type { Ended } from './kept'

// The turns of the person's local bots, in the order of the states and moves that turns.ts lists: one test each.

vi.mock('../log', () => ({ log: () => {}, toMain: () => {} }))
const { LocalTurns, CLAIM, POLL_MS, FLAG_MS, OFF_MS, MOST_BACKOFF_MS, ENGINE_GONE_MS, heldOf } = await import('./turns')
const { memoryStore } = await import('./kept')

const SCOPE = 'https://api.example|org_1|usr_1'
const offline = () => new GatewayError("Couldn't reach Nexus.", 0, null, null)
const leaseLost = () => new GatewayError('lease lost', 409, 'lease_lost', null)

let clock: number
let posts: { path: string; body: Record<string, unknown>; key?: string }[]
/** What the server answers, by path. A list answers once each, in order; the last one stays. */
let answers: Record<string, (unknown | Error)[]>
let features: Record<string, unknown> | Error
let engine: { ready: boolean; started: object[]; stopped: string[]; ends: (Ended | undefined | Error)[]; refuses: boolean; head: number }
let signedIn: boolean
const store = memoryStore()

beforeEach(() => {
  clock = 1_000_000
  posts = []
  answers = {}
  features = { localBotConversation: true }
  engine = { ready: true, started: [], stopped: [], ends: [undefined], refuses: false, head: 9 }
  signedIn = true
  agents = undefined
  for (const key of Object.keys(store.all)) delete store.all[key]
})

const answer = (path: string) => {
  const list = answers[path] ?? [{}]
  const next = list.length > 1 ? list.shift() : list[0]
  if (next instanceof Error) throw next
  return next
}
const rest = {
  post: async (path: string, body: Record<string, unknown>, headers?: Record<string, string>) => {
    posts.push({ path, body, key: headers?.['Idempotency-Key'] })
    return answer(path)
  },
  shared: async (path: string) => {
    expect(path).toBe('/v1/tenants/me')
    if (features instanceof Error) throw features
    return { features }
  },
}

let agents: (() => Promise<readonly string[] | undefined>) | undefined
const turns = () =>
  new LocalTurns({
    ...(agents && { agents }),
    rest: () => (signedIn ? (rest as never) : undefined),
    scope: () => (signedIn ? SCOPE : undefined),
    computer: () => 'computer_1',
    store,
    now: () => clock,
    engine: {
      ready: () => engine.ready,
      start: async (turn) => {
        if (engine.refuses) throw new Error('no agent')
        engine.started.push(turn)
        return { session: turn.session ?? 'ses_1', turn: 'turn_1', start: turn.session ? engine.head + 1 : 1 }
      },
      wait: async () => {
        const next = engine.ends.length > 1 ? engine.ends.shift() : engine.ends[0]
        if (next instanceof Error) throw next
        return next
      },
      stop: async (session) => void engine.stopped.push(session),
      head: async () => engine.head,
    },
  })

const claimed = (over: object = {}) => ({ run: { id: 'btr_1' }, token: 'tok_1', leaseUntilMs: clock + 60_000, bot: { id: 'bot_1', name: 'Scout', agent: 'claude-code' }, inputId: 'in_1', kind: 'message', generation: 3, opening: true, resumed: false, prompt: 'Look at CI', ...over })
const marks = () => posts.filter(({ path }) => path.endsWith('/marks')).map(({ body }) => (body.events as { kind: string }[]).map((event) => event.kind).join())
const held = () => store.all[SCOPE]?.held

/** Steps until `kind`, at most `most` times. */
async function until(runner: InstanceType<typeof LocalTurns>, kind: string, most = 8) {
  for (let n = 0; n < most && runner.state.kind !== kind; n++) await runner.step()
  expect(runner.state.kind).toBe(kind)
}
/** A turn that runs: claimed, started, and the server heard `user`. */
async function running() {
  answers[CLAIM] = [claimed(), null]
  const runner = turns()
  await runner.step()
  await runner.step()
  await runner.step()
  expect(runner.state.kind).toBe('running')
  expect(marks()).toEqual(['turnStart', 'user'])
  return runner
}

it('off → idle: signed in, with the engine and the feature, it claims; without any of them it stays off', async () => {
  signedIn = false
  expect(await turns().step()).toBe(OFF_MS)
  signedIn = true
  engine.ready = false
  expect(await turns().step()).toBe(OFF_MS)
  engine.ready = true
  answers[CLAIM] = [null]
  const runner = turns()
  expect(await runner.step()).toBe(POLL_MS)
  expect(runner.state.kind).toBe('idle')
  expect(posts).toEqual([{ path: CLAIM, body: { computerId: 'computer_1' }, key: expect.any(String) }])
})

it('idle → off: with the feature off, nothing is claimed, and the server is asked again only later', async () => {
  features = { localBotConversation: false }
  const runner = turns()
  expect(await runner.step()).toBe(FLAG_MS)
  expect(runner.state.kind).toBe('off')
  expect(posts).toEqual([])
})

it('idle → off: a server without local turns (404) is left alone', async () => {
  answers[CLAIM] = [new GatewayError('no', 404, 'not_found', null)]
  const runner = turns()
  expect(await runner.step()).toBe(FLAG_MS)
  expect(runner.state.kind).toBe('off')
  // The answer stands: the next step asks nothing.
  await runner.step()
  expect(posts).toHaveLength(1)
})

it('idle → idle: a claim without a turn (204) waits before it asks again', async () => {
  answers[CLAIM] = [null]
  const runner = turns()
  expect(await runner.step()).toBe(POLL_MS)
  expect(await runner.step()).toBe(POLL_MS)
  expect(posts).toHaveLength(2)
})

it('idle → claimed: the claim is kept on disk before anything runs', async () => {
  answers[CLAIM] = [claimed()]
  const runner = turns()
  expect(await runner.step()).toBe(0)
  expect(runner.state).toEqual({ kind: 'claimed', run: 'btr_1' })
  expect(held()).toMatchObject({ run: 'btr_1', token: 'tok_1', inputId: 'in_1', generation: 3, opening: true, prompt: 'Look at CI', bot: { id: 'bot_1', agent: 'claude-code' } })
  expect(held()!.began).toBeUndefined()
})

it('claimed → running: turnStart before the agent sees a word, then the message in a new session, then user', async () => {
  await running()
  expect(engine.started).toEqual([{ session: undefined, bot: { id: 'bot_1', name: 'Scout', agent: 'claude-code' }, prompt: 'Look at CI', key: 'btr_1' }])
  expect(posts[1]).toMatchObject({ path: '/v1/bots/local/turns/btr_1/marks', body: { token: 'tok_1', events: [{ kind: 'turnStart', inputId: 'in_1' }] } })
  expect(held()).toMatchObject({ began: true, told: true, session: 'ses_1', turn: 'turn_1', start: 1 })
})

it("claimed → running: a later turn of the same generation goes to the bot's one session; a new generation opens another", async () => {
  await running()
  engine.ends = ['done']
  const first = turns()
  await until(first, 'idle')
  answers[CLAIM] = [claimed({ run: { id: 'btr_2' }, token: 'tok_2', inputId: 'in_2', opening: false }), null]
  const second = turns()
  await until(second, 'running')
  expect(engine.started.at(-1)).toMatchObject({ session: 'ses_1', key: 'btr_2' })
  await until(second, 'idle')
  answers[CLAIM] = [claimed({ run: { id: 'btr_3' }, token: 'tok_3', inputId: 'in_3', opening: false, generation: 4 }), null]
  await until(turns(), 'running')
  expect(engine.started.at(-1)).toMatchObject({ session: undefined, key: 'btr_3' })
})

it('claimed → ending: an engine that refuses the message fails the turn', async () => {
  engine.refuses = true
  answers[CLAIM] = [claimed(), null]
  const runner = turns()
  await until(runner, 'ending')
  await until(runner, 'idle')
  expect(posts.at(-1)!.body.events).toEqual([{ kind: 'turnEnd', inputId: 'in_1', status: 'error', reason: 'start_failed' }])
})

it('running → running: a renew keeps the lease, well inside it', async () => {
  const runner = await running()
  answers['/v1/bots/local/turns/btr_1/renew'] = [{ runId: 'btr_1', leaseUntilMs: clock + 90_000, stop: false }]
  expect(await runner.step()).toBe(0)
  expect(posts.at(-1)).toEqual({ path: '/v1/bots/local/turns/btr_1/renew', body: { token: 'tok_1' }, key: undefined })
  expect(held()!.leaseUntilMs).toBe(clock + 90_000)
  expect(runner.state.kind).toBe('running')
})

it('running → ending → idle: the agent finished, and the server hears where the turn ended', async () => {
  const runner = await running()
  engine.ends = ['done']
  await until(runner, 'ending')
  await until(runner, 'idle')
  expect(posts.at(-1)!.body.events).toEqual([{ kind: 'turnEnd', inputId: 'in_1', status: 'completed' }])
  expect(held()).toBeUndefined()
  expect(runner.turnsOf('bot_1')).toEqual({ session: 'ses_1', generation: 3, turns: { btr_1: { start: 1, end: 9 } } })
})

it('running → ending: a renew that says stop stops the agent, and the turn ends interrupted', async () => {
  const runner = await running()
  answers['/v1/bots/local/turns/btr_1/renew'] = [{ runId: 'btr_1', leaseUntilMs: clock + 60_000, stop: true }]
  await until(runner, 'ending')
  expect(engine.stopped).toEqual(['ses_1'])
  await until(runner, 'idle')
  expect(posts.at(-1)!.body.events).toEqual([{ kind: 'turnEnd', inputId: 'in_1', status: 'interrupted' }])
})

it('any held → idle: lease_lost stops the agent and drops the turn, with no marker', async () => {
  const runner = await running()
  answers['/v1/bots/local/turns/btr_1/renew'] = [leaseLost()]
  expect(await runner.step()).toBe(0)
  expect(runner.state.kind).toBe('idle')
  expect(engine.stopped).toEqual(['ses_1'])
  expect(held()).toBeUndefined()
  expect(marks()).toEqual(['turnStart', 'user'])
})

it('any held → idle: a turn that is not one of this person’s (404) at its start runs nothing', async () => {
  answers[CLAIM] = [claimed(), null]
  answers['/v1/bots/local/turns/btr_1/marks'] = [new GatewayError('no', 404, 'not_found', null)]
  const runner = turns()
  await runner.step()
  await runner.step()
  expect(runner.state.kind).toBe('idle')
  expect(engine.started).toEqual([])
  expect(held()).toBeUndefined()
})

it('any held → idle: out of reach past the lease, the turn is the server’s again, and the agent stops', async () => {
  const runner = await running()
  answers['/v1/bots/local/turns/btr_1/renew'] = [offline()]
  const wait = await runner.step()
  // Tried again soon, inside the lease.
  expect(wait).toBeGreaterThan(0)
  expect(wait).toBeLessThan(60_000 / 3)
  expect(held()).toBeDefined()
  clock += 61_000
  await runner.step()
  expect(runner.state.kind).toBe('idle')
  expect(engine.stopped).toEqual(['ses_1'])
  expect(held()).toBeUndefined()
})

it('idle → backoff → idle: offline, it waits longer each time, never in a tight loop, and claims once it is back', async () => {
  answers[CLAIM] = [offline()]
  const runner = turns()
  const waits = []
  for (let n = 0; n < 9; n++) {
    if (n) clock += waits.at(-1)!
    waits.push(await runner.step())
  }
  expect(runner.state.kind).toBe('backoff')
  expect(waits.slice(0, 4)).toEqual([5_000, 10_000, 20_000, 40_000])
  expect(Math.max(...waits)).toBe(MOST_BACKOFF_MS)
  // Before its time, a step asks nothing.
  const asked = posts.length
  expect(await runner.step()).toBeGreaterThan(0)
  expect(posts).toHaveLength(asked)
  clock += MOST_BACKOFF_MS
  answers[CLAIM] = [claimed(), null]
  await runner.step()
  expect(runner.state.kind).toBe('claimed')
  // The same claim is asked for again after a lost answer: one key until an answer comes.
  expect(new Set(posts.filter(({ path }) => path === CLAIM).map(({ key }) => key)).size).toBe(1)
})

it('idle → backoff: a feature that cannot be read is a failure too', async () => {
  features = offline()
  const runner = turns()
  expect(await runner.step()).toBe(5_000)
  expect(runner.state.kind).toBe('backoff')
})

it('(quit) → held: after a quit mid-turn the next start renews the same turn and goes on with it', async () => {
  const first = await running()
  first.quit()
  const next = turns()
  answers['/v1/bots/local/turns/btr_1/renew'] = [{ runId: 'btr_1', leaseUntilMs: clock + 60_000, stop: false }]
  await next.step()
  expect(next.state.kind).toBe('running')
  expect(posts.at(-1)!.path).toBe('/v1/bots/local/turns/btr_1/renew')
  engine.ends = ['failed']
  await until(next, 'idle')
  expect(posts.at(-1)!.body.events).toEqual([{ kind: 'turnEnd', inputId: 'in_1', status: 'error' }])
  // Nothing was sent to the agent a second time.
  expect(engine.started).toHaveLength(1)
})

it('(quit) → held: a turn whose lease lapsed while the app was closed is dropped at the next start', async () => {
  const first = await running()
  first.quit()
  clock += 120_000
  answers['/v1/bots/local/turns/btr_1/renew'] = [leaseLost()]
  const next = turns()
  await next.step()
  expect(next.state.kind).toBe('idle')
  expect(held()).toBeUndefined()
  expect(engine.stopped).toEqual(['ses_1'])
})

it('(quit) → held: a quit between turnStart and the engine ends the turn failed, without running it', async () => {
  answers[CLAIM] = [claimed()]
  const first = turns()
  await first.step()
  store.write(SCOPE, { ...store.read(SCOPE), held: { ...held()!, began: true } })
  first.quit()
  const next = turns()
  await until(next, 'idle')
  expect(engine.started).toEqual([])
  expect(posts.at(-1)!.body.events).toEqual([{ kind: 'turnEnd', inputId: 'in_1', status: 'error', reason: 'app_closed' }])
})

it('running: an engine that stays away keeps the lease for a while, then fails the turn', async () => {
  const runner = await running()
  engine.ends = [new Error('engine restarts')]
  await runner.step()
  expect(runner.state.kind).toBe('running')
  expect(posts.at(-1)!.path).toBe('/v1/bots/local/turns/btr_1/renew')
  clock += ENGINE_GONE_MS + 1
  await until(runner, 'idle')
  expect(posts.at(-1)!.body.events).toEqual([{ kind: 'turnEnd', inputId: 'in_1', status: 'error', reason: 'engine_unavailable' }])
})

it('reads a claim whose run and bot are whole, and none without its lease', () => {
  expect(heldOf(claimed({ run: { id: 'btr_9', botId: 'bot_9' }, bot: { id: 'bot_9', model: 'm' } }))).toMatchObject({ run: 'btr_9', bot: { id: 'bot_9', model: 'm' } })
  expect(heldOf(claimed({ run: 'btr_9' }))).toBeUndefined()
  expect(heldOf(claimed({ resumed: true }))).toMatchObject({ resumed: true })
  expect(heldOf({ ...claimed(), token: '' })).toBeUndefined()
  expect(heldOf(null)).toBeUndefined()
})

it('idle → claimed: the claim names the agents installed here, read once until a poke', async () => {
  let reads = 0
  agents = async () => (reads++, ['claude', 'codex'])
  answers[CLAIM] = [null]
  const runner = turns()
  await runner.step()
  await runner.step()
  expect(posts.map(({ body }) => body)).toEqual([
    { computerId: 'computer_1', agents: ['claude', 'codex'] },
    { computerId: 'computer_1', agents: ['claude', 'codex'] },
  ])
  expect(reads).toBe(1)
  // Agents that cannot be read: the claim names none, so any bot's turn comes.
  agents = async () => undefined
  await turns().step()
  expect(posts.at(-1)!.body).toEqual({ computerId: 'computer_1' })
})

it('idle → claimed: a turn claimed again (resumed) that the engine here never took runs as new, under the same marker key', async () => {
  answers[CLAIM] = [claimed({ resumed: true }), null]
  const runner = turns()
  await until(runner, 'running')
  await runner.step()
  expect(marks()).toEqual(['turnStart', 'user'])
  expect(engine.started).toHaveLength(1)
})

it('idle → ending: a turn claimed again (resumed) that the engine here took before ends interrupted, not_resumed, without running again', async () => {
  await running()
  // The app lost the turn, such as a store written back, while the server still had it.
  store.write(SCOPE, { ...store.read(SCOPE), held: undefined })
  const started = engine.started.length
  answers[CLAIM] = [claimed({ resumed: true }), null]
  const next = turns()
  await next.step()
  expect(next.state.kind).toBe('ending')
  expect(engine.stopped).toEqual(['ses_1'])
  await until(next, 'idle')
  expect(posts.at(-1)!.body.events).toEqual([{ kind: 'turnEnd', inputId: 'in_1', status: 'interrupted', reason: 'not_resumed' }])
  expect(engine.started).toHaveLength(started)
})
