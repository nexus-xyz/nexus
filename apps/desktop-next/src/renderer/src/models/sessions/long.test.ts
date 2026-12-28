import { createElement } from 'react'
import { renderToString } from 'react-dom/server'
import { beforeEach, expect, it, vi } from 'vitest'
import type { SessionPush, WatchItem } from '@shared/nexus-kit/protocol/client'

// A long session on a small server that keeps logs and answers watches as the real ones do.

type Body = Record<string, unknown>
interface Watcher {
  session: string
  after: number
  take(item: WatchItem<SessionPush>): void
}
const server = vi.hoisted(() => ({
  logs: new Map<string, unknown[]>(),
  live: new Map<string, object>(),
  watchers: new Set<unknown>(),
  asked: [] as number[],
  /** Older parts wait for this. */
  gate: undefined as Promise<void> | undefined,
  refuses: false,
  noCall: false,
  /** The changes that went out. */
  requests: [] as string[],
  lists: new Set<(now: object, was: object) => void>(),
}))
vi.mock('@/services/core', () => ({
  newKey: () => 'k1',
  core: () => ({
    call: (_: string, { session }: { session: string }) => (server.noCall ? Promise.reject(new Error('unknown operation')) : Promise.resolve({ events: [], head: server.logs.get(session)?.length ?? 0 })),
    hello: () => null,
    request: (name: string) => (server.requests.push(name), new Promise(() => {})),
    statusChanges: () => () => {},
    watchSession(session: string, after: number, take: Watcher['take']) {
      const one: Watcher = { session, after, take }
      server.asked.push(after)
      const begin = async () => {
        if (server.asked.length > 1 && server.gate) await server.gate
        if (!server.watchers.has(one)) return
        if (server.asked.length > 1 && server.refuses) return take({ kind: 'ended', error: { type: 'api_error', code: 'gone', message: 'Gone.' } } as never)
        for (;;) {
          const events = (server.logs.get(session) ?? []).slice(one.after, one.after + 100)
          if (!events.length || !server.watchers.has(one)) break
          one.after += events.length
          take({ kind: 'push', push: { event: 'sessionEvents', payload: { session, events } } } as never)
        }
        if (server.watchers.has(one)) take(liveOf(session))
      }
      server.watchers.add(one)
      void Promise.resolve().then(begin)
      return { end: () => server.watchers.delete(one) }
    },
  }),
}))
vi.mock('./lists', () => ({ knownSession: (id: string) => ({ server: id.startsWith('nexus') ? 'nexus' : 'cloud', row: {} }), useServerOf: () => 'cloud', useLists: { subscribe: (listener: (now: object, was: object) => void) => (server.lists.add(listener), () => server.lists.delete(listener)) } }))
vi.mock('./sidebar', () => ({ sessionOf: () => 's' }))
// A full run of all tests can be slow.
vi.setConfig({ testTimeout: 30_000 })
const until = (true_: () => void) => vi.waitFor(true_, { timeout: 20_000 })
vi.stubGlobal('document', { hidden: false })
vi.stubGlobal('requestAnimationFrame', (draw: () => void) => setTimeout(draw))
vi.stubGlobal('cancelAnimationFrame', clearTimeout)

const { lastSeen, liveNow, readAhead, readBack, readOn, readTail, useLive, wholeness } = await import('./live')
const { post } = await import('./outbox')

const liveOf = (session: string) => ({ kind: 'push', push: { event: 'sessionLive', payload: { session, partials: [], prompts: [], ...server.live.get(session) } } }) as unknown as WatchItem<SessionPush>
const at = '2026-12-21T07:00:00Z'
const store = (session: string, ...bodies: Body[]) => {
  const log = server.logs.get(session) ?? []
  const events = bodies.map((event, n) => ({ seq: log.length + n + 1, at, event }))
  server.logs.set(session, [...log, ...events])
  return events
}
/** Stores and pushes to who watches. */
const say = (session: string, ...bodies: Body[]) => {
  const events = store(session, ...bodies)
  push(session, events)
  return events
}
function push(session: string, events: object[]) {
  for (const one of server.watchers as Set<Watcher>) if (one.session === session) one.take({ kind: 'push', push: { event: 'sessionEvents', payload: { session, events } } } as never)
}
const turn = (n: number, ...more: Body[]): Body[] => [
  { kind: 'user', text: `Ask ${n}` },
  { kind: 'turnStart', turnId: `t${n}` },
  { kind: 'tool', id: `c${n}`, name: 'Bash', input: { command: `run ${n}` } },
  { kind: 'toolResult', id: `c${n}`, output: 'ok' },
  ...more,
  { kind: 'text', id: `m${n}`, text: `Answer ${n}. ${'It works now. '.repeat(20)}` },
  { kind: 'turnEnd', turnId: `t${n}`, status: 'completed', durationMs: 5 },
]
const turns = (count: number, from = 1) => Array.from({ length: count }, (_, n) => turn(n + from)).flat()

let next = 0
/** Opens a session with these events, and answers its name once it shows. */
async function open(events: Body[], live: object = {}) {
  const session = `s${++next}`
  store(session, ...events)
  server.live.set(session, live)
  renderToString(createElement(() => (useLive(session, (s) => s.rows), null)))
  const shown = readBack(session, () => true)
  await shown
  return session
}
const asks = (session: string) => liveNow(session)!.rows.flatMap((row) => (row.kind === 'user' ? [row.text] : []))
beforeEach(() => {
  server.asked = []
  server.gate = undefined
  server.refuses = server.noCall = false
})

it('opens a long session with its end alone, and reads the rest in parts when asked', async () => {
  const session = await open(turns(500))
  const first = liveNow(session)!
  expect(server.asked).toEqual([2_800])
  expect(asks(session).at(-1)).toBe('Ask 500')
  expect(first.from).toBeGreaterThan(2_800)
  expect(first.rows[0]).toMatchObject({ kind: 'user' })
  const whole = await readBack(session)
  expect(whole!.from).toBe(0)
  expect(asks(session)).toEqual(Array.from({ length: 500 }, (_, n) => `Ask ${n + 1}`))
  // What was on the screen is the same objects, so none of it draws again.
  expect(first.rows.every((row) => whole!.rows.includes(row))).toBe(true)
  // Two more watches at the most, and none is left but the session's own.
  expect(server.asked.length).toBeLessThanOrEqual(3)
  expect([...(server.watchers as Set<Watcher>)].filter((one) => one.session === session)).toHaveLength(1)
})

it('opens a short session whole', async () => {
  const session = await open(turns(20))
  expect(liveNow(session)!.from).toBe(0)
  expect(asks(session)).toHaveLength(20)
})

it('falls back to the whole session on a server that does not say how long it is', async () => {
  server.noCall = true
  const session = await open(turns(300))
  expect(server.asked).toEqual([0])
  expect(liveNow(session)!.from).toBe(0)
  expect(asks(session)).toHaveLength(300)
})

it('says when a count of the whole session can be trusted', async () => {
  const session = await open(turns(500))
  expect(wholeness(liveNow(session)!)).toBe('reading')
  await readBack(session)
  expect(wholeness(liveNow(session)!)).toBe('whole')
  const broken = await open(turns(500))
  server.refuses = true
  await readBack(broken)
  expect(wholeness(liveNow(broken)!)).toBe('failed')
})

it('stops by itself in a very long session, and goes on when the person goes up', async () => {
  const session = await open(turns(1_500))
  readOn(session, new AbortController().signal)
  await until(() => expect(9_000 - liveNow(session)!.from).toBeGreaterThan(3_900))
  await new Promise((done) => setTimeout(done, 50))
  const { from } = liveNow(session)!
  expect(from).toBeGreaterThan(4_000)
  await readBack(session, (live) => live.from < from)
  expect(liveNow(session)!.from).toBeLessThan(from)
})

it('shows a question from an older part once it can say what it asks', async () => {
  const waits = { kind: 'approval', requestId: 'r1', toolUseId: 'c2', tool: 'Bash', input: { command: 'deploy' } }
  const session = await open([...turn(1), ...turn(2, waits), ...turns(400, 3)], { prompts: [{ requestId: 'r1', kind: 'approval', summary: 'Run deploy', options: [] }] })
  await until(() => expect(liveNow(session)!.prompts).toMatchObject([{ requestId: 'r1', ask: { input: { command: 'deploy' } } }]))
})

it('shows a question all the same when its part does not come', async () => {
  server.refuses = true
  const session = await open([...turn(1), ...turns(400, 2)], { prompts: [{ requestId: 'r1', kind: 'approval', summary: 'Run deploy', options: [] }] })
  await until(() => expect(liveNow(session)!.prompts).toMatchObject([{ summary: 'Run deploy' }]))
  expect(liveNow(session)!.stuck).toBe(true)
  // The person asks again.
  server.refuses = false
  expect((await readBack(session))!.from).toBe(0)
  expect(liveNow(session)!.stuck).toBeUndefined()
})

it('takes what comes while older parts are read, once, also when it comes twice', async () => {
  const session = await open(turns(400))
  let let_ = () => {}
  server.gate = new Promise((done) => (let_ = done))
  const whole = readBack(session)
  const said = say(session, ...turn(401))
  push(session, said)
  await until(() => expect(asks(session).at(-1)).toBe('Ask 401'))
  expect(liveNow(session)!.from).toBeGreaterThan(0)
  let_()
  await whole
  expect(asks(session)).toEqual(Array.from({ length: 401 }, (_, n) => `Ask ${n + 1}`))
})

it('keeps a part that came while nobody looks, and shows it when somebody asks', async () => {
  const session = await open(turns(1_000))
  const { from, rows } = liveNow(session)!
  let let_ = () => {}
  server.gate = new Promise((done) => (let_ = done))
  // The person goes elsewhere while it is on its way.
  const left = new AbortController()
  readOn(session, left.signal)
  await until(() => expect(server.asked).toHaveLength(2))
  left.abort()
  let_()
  await new Promise((done) => setTimeout(done, 100))
  expect(liveNow(session)).toMatchObject({ from })
  expect(liveNow(session)!.rows).toBe(rows)
  // It is not read a second time.
  await readBack(session, (live) => live.from < from)
  expect(server.asked).toHaveLength(2)
  expect(asks(session).at(-1)).toBe('Ask 1000')
  expect(asks(session).length).toBeGreaterThan(150)
})

it('goes back to a message in an older part when another window does', async () => {
  const session = await open(turns(400))
  // Before "Ask 11".
  say(session, { kind: 'rewind', before: 61 }, { kind: 'user', text: 'Ask 11, better' })
  await until(() => expect(asks(session).slice(-2)).toEqual(['Ask 10', 'Ask 11, better']))
  expect(liveNow(session)!.rows.at(-1)).toMatchObject({ earlier: [{ text: 'Ask 11' }] })
})

it('does not begin at a message that the agent got later', async () => {
  const queued = [{ kind: 'user', text: 'Later' }]
  const events = [...turns(200), ...turn(201, ...queued)]
  const seq = events.findIndex((one) => one.text === 'Later') + 1
  const session = await open([...events, { kind: 'turnStart', turnId: 'q' }, { kind: 'queueDelivered', seq }, { kind: 'text', id: 'mq', text: 'Now later.' }, { kind: 'turnEnd', turnId: 'q', status: 'completed' }, ...turns(20, 300)])
  expect(asks(session).filter((one) => one === 'Later').length).toBeLessThanOrEqual(1)
  const part = liveNow(session)!.rows
  const whole = (await readBack(session))!.rows
  expect(whole.slice(-part.length)).toEqual(part)
})

it('puts a message in its place that the agent read far behind where it opens', async () => {
  const words = Array.from({ length: 300 }, (_, n): Body => ({ kind: 'text', id: `w${n}`, text: `Word ${n}. ${'It works now. '.repeat(10)}` }))
  let let_ = () => {}
  server.gate = new Promise((done) => (let_ = done))
  const session = await open([...turns(100), { kind: 'user', text: 'Go' }, { kind: 'turnStart', turnId: 'long' }, words[0]!, { kind: 'user', text: 'And this' }, ...words.slice(1, 290), { kind: 'read', seq: 604 }, ...words.slice(290)])
  expect(asks(session)).toEqual([])
  let_()
  await until(() => expect(asks(session).at(-1)).toBe('And this'))
  expect(liveNow(session)!.rows.at(-11)).toMatchObject({ text: 'And this' })
})

it('starts over when the server has fewer events than before', async () => {
  const session = await open(turns(400))
  const own = [...(server.watchers as Set<Watcher>)].find((one) => one.session === session)!
  server.logs.set(session, [])
  own.take({ kind: 'restarted', error: { type: 'invalid_request_error', code: 'seq_ahead', message: 'x' } } as never)
  own.take({ kind: 'push', push: { event: 'sessionEvents', payload: { session, events: store(session, ...turn(1)) } } } as never)
  own.take(liveOf(session))
  await until(() => expect(asks(session)).toEqual(['Ask 1']))
  expect(liveNow(session)!.from).toBe(0)
})

it('shows a turn that is longer than any part from where it can', async () => {
  const steps = Array.from({ length: 3_000 }, (_, n) => [{ kind: 'tool', id: `x${n}`, name: 'Bash', input: { command: `${n}` } }, { kind: 'toolResult', id: `x${n}`, output: 'ok' }]).flat()
  const session = await open([{ kind: 'user', text: 'Go' }, { kind: 'turnStart', turnId: 'a' }, ...steps, { kind: 'user', text: 'And this' }], { turn: { id: 'a', state: 'running' }, queue: [{ turn: 'q', text: 'And this' }] })
  const live = liveNow(session)!
  expect(live.from).toBeGreaterThan(0)
  // It waits in the queue, so the transcript must know that it was sent while the agent worked.
  expect(live.rows.at(-1)).toMatchObject({ text: 'And this', midTurn: true })
  expect((await readBack(session))!.rows).toHaveLength(3_002)
})

it('opens in the middle of a long last turn, and counts nothing of it before all of it is here', async () => {
  const usage = { kind: 'usage', model: 'opus', inputTokens: 10, outputTokens: 1 }
  const step = (n: number): Body[] => [{ kind: 'text', id: `w${n}`, text: `Step ${n}. ${'It works now. '.repeat(10)}` }, { kind: 'tool', id: `x${n}`, name: 'Bash', input: { command: `${n}` } }, { kind: 'toolResult', id: `x${n}`, output: 'ok' }, usage]
  let let_ = () => {}
  server.gate = new Promise((done) => (let_ = done))
  // The agent says that it read the message once it is done.
  const session = await open([...turns(200), { kind: 'user', text: 'Long one' }, { kind: 'turnStart', turnId: 'long' }, ...Array.from({ length: 100 }, (_, n) => step(n)).flat(), { kind: 'read', seq: 1_201 }, { kind: 'turnEnd', turnId: 'long', status: 'completed', durationMs: 9_000 }])
  const first = liveNow(session)!
  // One part is enough to show it.
  expect(first.from).toBeGreaterThanOrEqual(1_404)
  expect(first.rows[0]).toMatchObject({ kind: 'text' })
  expect(first.rows.at(-1)).toMatchObject({ kind: 'end', durationMs: 9_000, used: { model: 'opus', tokens: 0 } })
  let_()
  const back = (await readBack(session, ({ rows }) => rows.some((row) => row.kind === 'user' && row.text === 'Long one')))!
  expect(back.rows.at(-1)).toMatchObject({ kind: 'end', used: { tokens: 1_100 } })
  // What was on the screen is the same objects but for the count.
  expect(first.rows.slice(0, -1).every((row) => back.rows.includes(row))).toBe(true)
})

it('reads the session that the pointer rests on, one at a time, and lets go when it leaves', async () => {
  vi.useFakeTimers()
  try {
    const watched = (session: string) => [...(server.watchers as Set<Watcher>)].filter((one) => one.session === session).length
    for (const session of ['near1', 'near2', 'nexus1']) store(session, ...turns(400))
    // It passes over the row.
    readAhead('near1')()
    await vi.advanceTimersByTimeAsync(1_000)
    expect(server.asked).toEqual([])
    readAhead('nexus1')
    await vi.advanceTimersByTimeAsync(1_000)
    expect(server.asked).toEqual([])
    readAhead('near1')
    await vi.advanceTimersByTimeAsync(200)
    expect(liveNow('near1')).toMatchObject({ loaded: true })
    const far = readAhead('near2')
    await vi.advanceTimersByTimeAsync(200)
    expect([watched('near1'), watched('near2')]).toEqual([0, 1])
    // The person opens it: nothing is read again, and leaving the row does not take it away.
    renderToString(createElement(() => (useLive('near2', (s) => s.rows), null)))
    far()
    expect(watched('near2')).toBe(1)
    expect(server.asked).toHaveLength(2)
    const third = readAhead('near1')
    await vi.advanceTimersByTimeAsync(200)
    third()
    expect(watched('near1')).toBe(0)
  } finally {
    vi.useRealTimers()
  }
})

it('shows the kept part of a session at once, then only what came since', async () => {
  const session = `again_${++next}`
  store(session, ...turns(3))
  await readTail(session, 'cloud')
  const asked = server.asked.length
  const since = store(session, ...turn(4))
  const answers = () => liveNow(session)!.rows.filter((row) => row.kind === 'text').length
  renderToString(createElement(() => (useLive(session, (s) => s.loaded), null)))
  // Before any answer of the server.
  expect(liveNow(session)!.loaded).toBe(true)
  expect(answers()).toBe(3)
  await until(() => expect(answers()).toBe(4))
  expect(server.asked[asked]).toBe(since[0]!.seq - 1)
})

const show = (session: string) => renderToString(createElement(() => (useLive(session, (s) => s.loaded), null)))

it('keeps nothing of a session that is gone from the lists, also one that is not open', async () => {
  const session = `gone_${++next}`
  store(session, ...turns(3))
  await readTail(session, 'cloud')
  const listed = (...ids: string[]) => ({ sessions: new Map(ids.map((id) => [id, {}])), beside: new Map() })
  for (const listener of server.lists) listener(listed(), listed(session))
  show(session)
  expect(liveNow(session)!.loaded).toBe(false)
})

it('offers no turn or question of the kept part, and sends once, until the server has answered', async () => {
  const session = `asking_${++next}`
  store(session, ...turns(3), { kind: 'user', text: 'Ask 4' }, { kind: 'turnStart', turnId: 't4' }, { kind: 'tool', id: 'c4', name: 'Bash', input: { command: 'rm x' } }, { kind: 'approval', requestId: 'r1', toolUseId: 'c4', toolName: 'Bash', input: {} })
  await readTail(session, 'cloud')
  server.live.set(session, { prompts: [{ requestId: 'r1', kind: 'approval', options: [] }], turn: { id: 't4', state: 'running', startedAt: at } })
  show(session)
  const then = liveNow(session)!
  expect([then.loaded, then.kept, then.turn, then.prompts.length, lastSeen(session)]).toEqual([true, true, undefined, 0, undefined])
  const sent = server.requests.length
  void post(session, 'and then?', { after: lastSeen(session) })
  await until(() => expect(liveNow(session)!.kept).toBeUndefined())
  expect(liveNow(session)!.turn?.id).toBe('t4')
  expect(liveNow(session)!.prompts).toHaveLength(1)
  const sends = () => server.requests.slice(sent).filter((name) => name === 'sendSessionMessage')
  await until(() => expect(liveNow(session)!.rows.filter((row) => row.kind === 'user' && row.text === 'and then?')).toHaveLength(1))
  await new Promise((done) => setTimeout(done, 300))
  expect(sends()).toHaveLength(1)
})
