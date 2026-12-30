import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { Client } from '../nexus-kit/protocol/client'
import { SessionStore } from '../nexus-kit/protocol/session-store'
import type { SessionRow, SessionsChanged } from '../nexus-kit/protocol/types'
import { servedTransport } from '../served'
import { CloudReads } from './server'

// With the client that the page has, so an answer that it would not take fails here.

type Answer = (params: URLSearchParams) => unknown
let routes: Record<string, Answer>
let asked: string[]
let removes: (path: string) => unknown
const refused = (status: number) => () => {
  throw Object.assign(new Error('No.'), { status })
}
const get = async (path: string) => {
  asked.push(path)
  const url = new URL(path, 'http://gw')
  return (routes[url.pathname] ?? refused(404))(url.searchParams) as never
}
const view = (id: string, more: object = {}) => ({ id, title: id, agent: 'claude', state: 'running', lifecycle: 'idle', location: 'cloud', createdAt: '2026-12-01T00:00:00Z', updatedAt: '2026-12-02T00:00:00Z', threadId: `th_${id}`, machine: { id: `cm_${id}` }, ...more })
const HISTORY = '/v1/cloud/machines/cm_a/history/th_a/events'
/** A history as Gateway pages it. */
const history = (bodies: (object | null)[], first = 1): Answer => (query) => {
  const all = bodies.map((body, n) => ({ seq: first + n, at: 1_000 * n, body: body && JSON.stringify(body), ...(!body && { omittedBytes: 9 }) }))
  const limit = Number(query.get('limit'))
  const [after, before] = [query.get('after'), query.get('before')]
  const events = after !== null ? all.filter(({ seq }) => seq > Number(after)).slice(0, limit) : all.filter(({ seq }) => seq < Number(before ?? Infinity)).slice(-limit)
  return { enabled: true, firstSeq: first, lastSeq: first + all.length - 1, events }
}

let server: CloudReads
let client: Client
beforeEach(() => {
  asked = []
  routes = { '/v1/sessions': () => ({ sessions: [view('a')], nextCursor: null }), '/v1/sessions/a': () => view('a'), '/v1/chat/sessions': () => ({ sessions: [] }) }
  removes = refused(500)
  server = new CloudReads(() => ({ get, delete: async (path) => (asked.push(`DELETE ${path}`), removes(path) as never) }), { id: 'org_a', name: 'A' })
  client = new Client({ client: { name: 'test', version: '1' } }, servedTransport(async () => server))
})
afterEach(() => {
  client.close()
  server.end()
  vi.useRealTimers()
})

it('lists every page of sessions and both kinds of chats, and says what each is doing', async () => {
  routes['/v1/sessions'] = (query) => (query.get('cursor') ? { sessions: [view('c', { lifecycle: 'needs-you', projectId: 'p', parentSessionId: 'a' })], nextCursor: null } : { sessions: [view('a'), view('b', { lifecycle: 'running' }), { odd: 1 }], nextCursor: 'n' })
  routes['/v1/chat/sessions'] = (query) => ({ sessions: [{ id: query.get('archived') === 'only' ? 'old' : 'new', title: 'T', archived: query.get('archived') === 'only', createdAt: '2026-12-01T00:00:00Z', updatedAt: '2026-12-01T00:00:00Z' }] })
  const { rows } = await client.call('listSessions', {})
  const of = (id: string) => rows.find((row) => row.id === id) as SessionRow
  expect(rows.map(({ id }) => id).sort()).toEqual(['a', 'b', 'c', 'new', 'old'])
  expect([of('a').busy, of('b').busy, of('c').openPrompts, of('c').project, of('c').parent, of('a').org]).toEqual([false, true, 1, 'p', 'a', 'org_a'])
  expect([of('new').kind, of('new').archived, of('old').archived]).toEqual(['chat', false, true])
})

it('brings what is new to the list, and what is gone with the next whole look', async () => {
  vi.useFakeTimers()
  const list: SessionsChanged[] = []
  client.watchSessions({}, (item) => item.kind === 'push' && list.push(item.push))
  await vi.advanceTimersByTimeAsync(10)
  expect(list.at(-1)).toMatchObject({ reset: true, more: false, rows: [{ id: 'a' }] })
  routes['/v1/sessions'] = () => ({ sessions: [view('b')], nextCursor: null })
  // Up to a fifth later than a minute.
  await vi.advanceTimersByTimeAsync(72_000)
  expect(list.at(-1)).toMatchObject({ rows: [{ id: 'b' }], removed: [] })
  server.looked()
  await vi.advanceTimersByTimeAsync(3 * 60_000)
  server.looked()
  await vi.advanceTimersByTimeAsync(3 * 60_000)
  expect(list.at(-1)).toMatchObject({ rows: [], removed: ['a'] })
  // Nobody looks: nothing is asked.
  client.close()
  await vi.advanceTimersByTimeAsync(0)
  asked = []
  await vi.advanceTimersByTimeAsync(10 * 60_000)
  expect(asked).toEqual([])
})

it('gives a session from its first event to its last, and then what comes', async () => {
  vi.useFakeTimers()
  const bodies: (object | null)[] = [{ kind: 'user', text: 'Hi' }, { kind: 'turnStart', turnId: 't1' }, ...Array.from({ length: 250 }, (_, n) => ({ kind: 'text', id: `m${n}`, text: 'x' })), null]
  routes[HISTORY] = (query) => history(bodies)(query)
  const store = new SessionStore('a')
  client.watchSession('a', 0, (item) => void store.take(item))
  await vi.advanceTimersByTimeAsync(10)
  expect(store.phase.kind).toBe('live')
  expect(store.events.length).toBe(253)
  expect(store.events[0]!.turn).toBeNull()
  expect(store.events[200]!.turn).toBe('t1')
  expect(store.events[252]!.event).toMatchObject({ kind: 'omitted', bytes: 9 })
  bodies.push({ kind: 'turnEnd', turnId: 't1', status: 'completed' })
  await vi.advanceTimersByTimeAsync(72_000)
  expect(store.events.at(-1)).toMatchObject({ seq: 254, turn: 't1' })
  expect(store.currentTurn).toBeUndefined()
})

it('knows the turn of an event in the middle, and keeps a place for events that are gone', async () => {
  routes[HISTORY] = history([{ kind: 'turnStart', turnId: 't1' }, { kind: 'text', text: 'a' }, { kind: 'text', text: 'b' }], 4)
  const middle = await client.call('listSessionEvents', { session: 'a', after: 5, limit: 1 })
  expect(middle).toMatchObject({ head: 6, events: [{ seq: 6, turn: 't1' }] })
  const start = await client.call('listSessionEvents', { session: 'a', after: 0 })
  expect(start.events.map(({ seq, event }) => [seq, event.kind])).toEqual([[1, 'omitted'], [2, 'omitted'], [3, 'omitted']])
})

it('says why a session has no messages', async () => {
  const words = async () => (await client.call('listSessionEvents', { session: 'a' })).events[0]?.event.text
  expect(await words()).toContain('deleted with its machine')
  routes[HISTORY] = () => ({ enabled: false, firstSeq: null, lastSeq: null, events: [] })
  expect(await words()).toContain('only on its machine')
})

it('turns the messages of a chat into turns', async () => {
  const at = (n: number) => new Date(n * 1000).toISOString()
  routes['/v1/chat/sessions'] = (query) => ({ sessions: query.get('archived') === 'only' ? [] : [{ id: 'c', title: 'C', createdAt: at(1), updatedAt: at(9) }] })
  routes['/v1/chat/sessions/c'] = () => ({
    messages: [
      { id: 'q0', role: 'user', content: 'Gone', rewound: true, createdAt: at(1) },
      { id: 'q1', role: 'user', content: 'Hi', createdAt: at(2), attachments: [{ name: 'a.png' }] },
      { id: 'a1', role: 'assistant', content: 'Hello', status: 'complete', costUsd: 0.5, createdAt: at(4), sources: [{ query: 'x', title: 'T', url: 'https://t' }] },
      { id: 'q2', role: 'user', content: 'Again', createdAt: at(5) },
      { id: 'a2', role: 'assistant', content: 'refusal', status: 'refused', error: { status: 402, message: 'No credit.' }, createdAt: at(6) },
      { id: 'q3', role: 'user', content: 'And', createdAt: at(7) },
    ],
  })
  await client.call('listSessions', {})
  const { events, head } = await client.call('listSessionEvents', { session: 'c' })
  expect(events.map(({ event }) => event.kind)).toEqual(['turnStart', 'user', 'notice', 'tool', 'toolResult', 'text', 'turnEnd', 'turnStart', 'user', 'error', 'turnEnd', 'turnStart', 'user', 'turnEnd'])
  expect(events.filter(({ event }) => event.kind === 'turnEnd').map(({ event }) => [event.status, event.durationMs, event.error])).toEqual([['completed', 2000, null], ['error', 1000, 'No credit.'], ['interrupted', 0, null]])
  expect(events.map(({ seq }) => seq)).toEqual(events.map((_, n) => n + 1))
  expect(head).toBe(events.length)
})

it('refuses every change, and asks Gateway for none', async () => {
  for (const [call, args] of [['sendSessionMessage', { session: 'a', text: 'x' }], ['deleteSession', { session: 'a' }], ['updateSession', { session: 'a', archived: true }], ['createSession', { text: 'x' }], ['answerSessionPrompt', { session: 'a' }]] as const)
    await expect(client.call(call, { ...args, idempotencyKey: 'k' } as never)).rejects.toMatchObject({ code: 'cloud_read_only' })
  expect(asked).toEqual([])
})

it('deletes a session where Gateway says that it can, and it does not come back', async () => {
  routes['/v1/sessions'] = () => ({ sessions: [view('a', { canDelete: true }), view('b', { canDelete: false }), view('c')], nextCursor: null })
  const list: SessionsChanged[] = []
  client.watchSessions({}, (item) => item.kind === 'push' && list.push(item.push))
  await client.call('listSessions', {})
  for (const session of ['b', 'c']) await expect(client.call('deleteSession', { session, idempotencyKey: session })).rejects.toMatchObject({ code: 'cloud_read_only' })
  expect(asked.filter((path) => path.startsWith('DELETE'))).toEqual([])
  removes = (path) => {
    if (!path.includes('discardUncommitted=true')) throw Object.assign(new Error('Not pushed.'), { status: 409, code: 'confirmation_required' })
  }
  await expect(client.call('deleteSession', { session: 'a', idempotencyKey: '1' })).rejects.toMatchObject({ code: 'confirmation_required' })
  expect(list.some(({ removed }) => removed?.length)).toBe(false)
  await client.call('deleteSession', { session: 'a', discardUncommitted: true, idempotencyKey: '2' })
  await vi.waitFor(() => expect(list.at(-1)).toMatchObject({ removed: ['a'] }))
  // This Gateway's list still has it.
  const { rows } = await client.call('listSessions', {})
  expect(rows.map(({ id }) => id)).toEqual(['b', 'c'])
})

it('a session that an earlier try deleted is deleted', async () => {
  routes['/v1/sessions'] = () => ({ sessions: [view('a', { canDelete: true })], nextCursor: null })
  await client.call('listSessions', {})
  removes = refused(404)
  await client.call('deleteSession', { session: 'a', idempotencyKey: '1' })
  expect((await client.call('listSessions', {})).rows).toEqual([])
})

it('a session of nobody is not there', async () => {
  await expect(client.call('getSession', { session: 'nope' })).rejects.toMatchObject({ code: 'session_not_found' })
})

it('is away while Gateway is not reached, and back with it', async () => {
  vi.useFakeTimers()
  const was = routes
  routes = { '/v1/sessions': refused(0), '/v1/chat/sessions': refused(0) }
  let rows = 0
  client.watchSessions({}, (item) => item.kind === 'push' && (rows = item.push.rows?.length ?? 0))
  await vi.advanceTimersByTimeAsync(5_000)
  expect(client.status().kind).not.toBe('up')
  routes = was
  await vi.advanceTimersByTimeAsync(60_000)
  expect([client.status().kind, rows]).toEqual(['up', 1])
})

it('asks for nothing while nobody looks for long, and reads on at once when somebody does', async () => {
  vi.useFakeTimers()
  routes[HISTORY] = history([{ kind: 'user', text: 'one' }])
  client.watchSessions({}, () => {})
  client.watchSession('a', 0, () => {})
  await vi.advanceTimersByTimeAsync(4 * 60_000)
  expect(asked.length).toBeGreaterThan(8)
  await vi.advanceTimersByTimeAsync(2 * 60_000)
  asked = []
  await vi.advanceTimersByTimeAsync(8 * 60 * 60_000)
  expect(asked).toEqual([])
  server.looked()
  await vi.advanceTimersByTimeAsync(10)
  expect(asked.some((path) => path.startsWith('/v1/sessions?'))).toBe(true)
  expect(asked.some((path) => path.startsWith(HISTORY))).toBe(true)
  asked = []
  await vi.advanceTimersByTimeAsync(3 * 60_000)
  expect(asked.length).toBeGreaterThan(3)
})

it('stops with the window that is hidden, and going back and forth asks for no more', async () => {
  vi.useFakeTimers()
  routes[HISTORY] = history([{ kind: 'user', text: 'one' }])
  client.watchSessions({}, () => {})
  client.watchSession('a', 0, () => {})
  await vi.advanceTimersByTimeAsync(10)
  server.looked(false)
  asked = []
  for (let n = 0; n < 10; n++) {
    server.looked()
    await vi.advanceTimersByTimeAsync(1_000)
    server.looked(false)
    await vi.advanceTimersByTimeAsync(1_000)
  }
  expect(asked).toEqual([])
  await vi.advanceTimersByTimeAsync(4 * 60_000)
  expect(asked).toEqual([])
  server.looked()
  await vi.advanceTimersByTimeAsync(10)
  expect(asked.filter((path) => path.startsWith('/v1/sessions?')).length).toBe(1)
  expect(asked.filter((path) => path.startsWith(HISTORY)).length).toBe(1)
})

it('waits longer each time that Gateway asks for fewer calls, and goes on as before after an answer', async () => {
  vi.useFakeTimers()
  client.watchSessions({}, () => {})
  await vi.advanceTimersByTimeAsync(10)
  const calls = async (minutes: number) => {
    asked = []
    for (let n = 0; n < minutes; n++) {
      server.looked()
      await vi.advanceTimersByTimeAsync(60_000)
    }
    return asked.filter((path) => path.startsWith('/v1/sessions?')).length
  }
  const fine = routes['/v1/sessions']!
  routes['/v1/sessions'] = refused(429)
  // After 30 s, 1, 2, 4 and 8 minutes, and then every 10.
  expect(await calls(60)).toBeLessThan(12)
  routes['/v1/sessions'] = fine
  await calls(11)
  expect(await calls(10)).toBeGreaterThan(7)
})

it('is no steady stream: calls in an hour with the list open, with a session open, with one at work, and hidden', async () => {
  vi.useFakeTimers()
  routes[HISTORY] = history([{ kind: 'user', text: 'one' }])
  client.watchSessions({}, () => {})
  await vi.advanceTimersByTimeAsync(10)
  const hour = async (looks = true) => {
    server.looked()
    asked = []
    for (let n = 0; n < 60; n++) {
      if (looks) server.looked()
      await vi.advanceTimersByTimeAsync(60_000)
    }
    return asked.length
  }
  const list = await hour()
  client.watchSession('a', 0, () => {})
  await vi.advanceTimersByTimeAsync(10)
  const open = await hour()
  routes['/v1/sessions'] = () => ({ sessions: [view('a', { lifecycle: 'running' })], nextCursor: null })
  await hour()
  const busy = await hour()
  const hidden = await hour(false)
  asked = []
  await vi.advanceTimersByTimeAsync(60 * 60_000)
  console.info(`REST calls in an hour: list ${list}, and an open session ${open}, and it works ${busy}, hidden ${hidden}, then ${asked.length}`)
  expect(list).toBeLessThan(150)
  expect(open).toBeLessThan(220)
  expect(busy).toBeLessThan(520)
  expect(hidden).toBeLessThan(60)
  expect(asked).toEqual([])
})

it('keeps room answers and their descendants out of personal history in any page order', async () => {
  const root = view('thread', { startedBy: { kind: 'room', id: 'message' } })
  const child = view('child', { parentSessionId: 'thread', archived: true })
  routes['/v1/sessions'] = (query) => query.get('cursor')
    ? { sessions: [root, view('mine')], nextCursor: null }
    : { sessions: [child, view('nested', { parentSessionId: 'child' })], nextCursor: 'next' }
  routes['/v1/sessions/thread'] = () => root
  routes['/v1/sessions/child'] = () => child
  await expect(client.call('getSession', { session: 'child' })).rejects.toMatchObject({ code: 'session_not_found' })
  const { rows } = await client.call('listSessions', {})
  expect(rows.map(({ id }) => id)).toEqual(['mine'])
  await expect(client.call('getSession', { session: 'thread' })).rejects.toMatchObject({ code: 'session_not_found' })
  await expect(client.call('getSession', { session: 'nested' })).rejects.toMatchObject({ code: 'session_not_found' })
})
