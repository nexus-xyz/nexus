import { createElement } from 'react'
import { renderToString } from 'react-dom/server'
import { expect, it, vi } from 'vitest'
import type { SessionPush, WatchItem } from '@shared/nexus-kit/protocol/client'

const nobody = vi.hoisted(() => (_: unknown) => {})
const wire = vi.hoisted(() => ({ push: nobody, answer: (_: unknown) => {}, from: {} as Record<string, number[]>, ended: [] as string[], pushes: {} as Record<string, (item: unknown) => void>, row: { state: 'running', openPrompts: 1 }, ends: 'failed', open: [] as string[], asked: 0, changed: new Set<(now: object, was: object) => void>() }))
vi.mock('@/services/core', () => ({
  newKey: () => 'k1',
  core: () => ({
    hello: () => undefined,
    call: (name: string) => (name === 'getSession' ? (wire.asked++, Promise.resolve({ row: { state: wire.ends }, prompts: wire.open.map((requestId) => ({ requestId })) })) : Promise.resolve({ events: [], head: 0 })),
    request: () => new Promise((done) => (wire.answer = done)),
    statusChanges: () => () => {},
    watchSession: (session: string, after: number, take: (item: unknown) => void) => ((wire.push = wire.pushes[session] = take), (wire.from[session] ??= []).push(after), { end: () => void wire.ended.push(session) }),
  }),
}))
vi.mock('./lists', () => ({
  knownSession: () => ({ server: 'cloud', row: wire.row }),
  useLists: { subscribe: (changed: () => void) => (wire.changed.add(changed), () => {}) },
  useServerOf: () => 'cloud',
  takeRow: (_: string, row: { state: string; openPrompts: number }) => {
    const all = (row: object) => ({ sessions: { get: () => ({ row }) } })
    const was = wire.row
    wire.row = row
    for (const changed of wire.changed) changed(all(row), all(was))
  },
}))
vi.mock('./sidebar', () => ({ sessionOf: () => 's' }))
const { liveNow, useLive } = await import('./live')
const { takeCloudOff } = await import('../connection')
const { sendFirst, sendMessage } = await import('./actions')
const { unsentOf } = await import('./outbox')

const said = (seq: number, turn: string) => ({ seq, turn, at: new Date(0).toISOString(), event: { kind: 'user', text: 'go on' } })
const events = (...events: object[]) => wire.push({ kind: 'push', push: { event: 'sessionEvents', payload: { session: 's', events } } } as unknown as WatchItem<SessionPush>)

const watched = () => vi.waitFor(() => expect(wire.push).not.toBe(nobody))
const shown = () => liveNow('s')!.rows.map((row) => (row.kind === 'user' ? (row.sending ?? 'there') : row.kind))

vi.stubGlobal('document', { hidden: false })
vi.stubGlobal('requestAnimationFrame', (draw: () => void) => setTimeout(draw))
vi.stubGlobal('cancelAnimationFrame', clearTimeout)

it('an older message with the same words does not pass for one sent before the session was here', async () => {
  // A view opens the session.
  renderToString(createElement(() => (useLive('s', (s) => s.rows), null)))
  sendMessage('s', 'go on')
  await watched()
  events(said(1, 't0'))
  await vi.waitFor(() => expect(shown()).toEqual(['there', 'sending']))
  expect(unsentOf('s')).toHaveLength(1)
  // Its own event comes before the answer that names its turn.
  events(said(2, 't1'))
  await vi.waitFor(() => expect(shown()).toEqual(['there', 'there', 'sending']))
  wire.answer({ turn: 't1', queued: false })
  await vi.waitFor(() => expect(shown()).toEqual(['there', 'there']))
  expect(unsentOf('s')).toEqual([])
})

it('a message whose event names no turn is shown once, also when it was sent before the session was here', async () => {
  wire.push = nobody
  renderToString(createElement(() => (useLive('s2', (s) => s.rows), null)))
  sendMessage('s2', 'go on')
  await watched()
  wire.answer({ turn: 't9', queued: false })
  const at = new Date(0).toISOString()
  wire.push({ kind: 'push', push: { event: 'sessionEvents', payload: { session: 's2', events: [{ seq: 1, at, event: { kind: 'user', text: 'go on' } }, { seq: 2, at, turn: 't9', event: { kind: 'turnStart', turnId: 't9' } }] } } } as unknown as WatchItem<SessionPush>)
  await vi.waitFor(() => expect(liveNow('s2')!.rows.map((row) => (row.kind === 'user' ? (row.sending ?? 'there') : row.kind))).toEqual(['there']))
  expect(unsentOf('s2')).toEqual([])
})

it('the first message to a new side chat is shown once before the send is answered', async () => {
  wire.push = nobody
  sendFirst('s3', 'what is here')
  renderToString(createElement(() => (useLive('s3', (s) => s.rows), null)))
  await watched()
  const at = new Date(0).toISOString()
  wire.push({ kind: 'push', push: { event: 'sessionEvents', payload: { session: 's3', events: [{ seq: 1, at, event: { kind: 'user', text: 'what is here' } }] } } } as unknown as WatchItem<SessionPush>)
  await vi.waitFor(() => expect(liveNow('s3')!.rows.map((row) => (row.kind === 'user' ? (row.sending ?? 'there') : row.kind))).toEqual(['there']))
})

it('a cloud session that ends while it asks, asks no more, runs no more and says so, as soon as its queue is gone', async () => {
  wire.push = nobody
  renderToString(createElement(() => (useLive('s5', (s) => s.rows), null)))
  await watched()
  const at = new Date(0).toISOString()
  const push = (event: string, payload: object) => wire.push({ kind: 'push', push: { event, payload: { session: 's5', ...payload } } } as unknown as WatchItem<SessionPush>)
  const waits = { turn: 't2', text: 'and then', queuedAt: at, held: false }
  push('sessionLive', { head: 0, turn: { id: 't1', startedAt: at, state: 'needsYou' }, partials: [], prompts: [{ requestId: 'r1', kind: 'permission', options: [] }], queue: [waits] })
  push('sessionEvents', { events: [{ seq: 1, at, event: { kind: 'user', text: 'go on' } }, { seq: 2, at, turn: 't1', event: { kind: 'turnStart', turnId: 't1' } }] })
  await vi.waitFor(() => expect(liveNow('s5')).toMatchObject({ turn: { id: 't1' }, prompts: [{ requestId: 'r1' }], queue: [waits] }))
  expect(wire.asked).toBe(0)
  push('sessionQueue', { queue: [] })
  await vi.waitFor(() => expect(liveNow('s5')!.turn).toBeUndefined())
  expect(liveNow('s5')!.prompts).toEqual([])
  expect(liveNow('s5')!.rows.at(-1)).toMatchObject({ kind: 'note', text: expect.stringContaining('ended before the agent finished') })
  expect(wire.asked).toBe(1)
})

it('a new question shows without a blink when its row is late, and one that the server has no more goes', async () => {
  const { takeRow } = (await import('./lists')) as unknown as { takeRow(server: string, row: object): void }
  Object.assign(wire, { push: nobody, row: { state: 'running', openPrompts: 0 }, ends: 'running', open: ['r1'], asked: 0 })
  renderToString(createElement(() => (useLive('s8', (s) => s.rows), null)))
  await watched()
  const at = new Date(0).toISOString()
  const push = (event: string, payload: object) => wire.push({ kind: 'push', push: { event, payload: { session: 's8', ...payload } } } as unknown as WatchItem<SessionPush>)
  push('sessionLive', { head: 0, turn: null, partials: [], prompts: [], queue: [] })
  // The event comes first, and an old row after it.
  const asks = (seq: number, requestId: string) => ({ seq, at, turn: 't1', event: { kind: 'approval', requestId, toolUseId: requestId, tool: 'Bash', input: {} } })
  push('sessionEvents', { events: [{ seq: 1, at, turn: 't1', event: { kind: 'turnStart', turnId: 't1' } }, asks(2, 'r1')] })
  await vi.waitFor(() => expect(liveNow('s8')!.prompts).toHaveLength(1))
  const counts: number[] = []
  const until = Date.now() + 1_300
  takeRow('cloud', { state: 'running', openPrompts: 0 })
  while (Date.now() < until) {
    counts.push(liveNow('s8')!.prompts.length)
    await new Promise((done) => setTimeout(done, 10))
  }
  expect(new Set(counts)).toEqual(new Set([1]))
  // Then the machine is gone: no event says it, and the row counts none.
  takeRow('cloud', { state: 'running', openPrompts: 1 })
  wire.open = []
  takeRow('cloud', { state: 'running', openPrompts: 0 })
  await vi.waitFor(() => expect(liveNow('s8')!.prompts).toEqual([]), 3_000)
})

it('a message on its way shows its files by their names, and calls none of them a picture that is none', async () => {
  wire.push = nobody
  const uploaded = { server: 'cloud' as const, session: 's7', id: 'up_1', at: 0 }
  sendMessage('s7', 'read these', [{ id: 'a', name: 'notes.txt', type: 'text/plain', size: 3, uploaded }, { id: 'b', name: 'cake.png', type: 'image/png', size: 3, uploaded: { ...uploaded, id: 'up_2' } }])
  renderToString(createElement(() => (useLive('s7', (s) => s.rows), null)))
  await watched()
  const at = new Date(0).toISOString()
  wire.push({ kind: 'push', push: { event: 'sessionEvents', payload: { session: 's7', events: [{ seq: 1, at, event: { kind: 'user', text: 'hello' } }] } } } as unknown as WatchItem<SessionPush>)
  await vi.waitFor(() => expect(liveNow('s7')!.rows).toMatchObject([{ text: 'hello' }, { kind: 'user', sending: 'sending', images: [{ type: 'text/plain', name: 'notes.txt' }, { type: 'image/png', name: 'cake.png' }] }]))
})

it('an open cloud session starts over when the server that has it changes: the two number events apart', async () => {
  takeCloudOff('server')
  wire.push = nobody
  renderToString(createElement(() => (useLive('s4', (s) => s.rows), null)))
  await watched()
  const give = (events: object[]) => wire.pushes.s4!({ kind: 'push', push: { event: 'sessionEvents', payload: { session: 's4', events } } } as unknown as WatchItem<SessionPush>)
  const at = new Date(0).toISOString()
  const texts = () => liveNow('s4')!.rows.map((row) => ('text' in row ? row.text : row.kind))
  give([1, 2, 3].map((seq) => ({ seq, at, event: { kind: 'user', text: `read ${seq}` } })))
  await vi.waitFor(() => expect(texts()).toEqual(['read 1', 'read 2', 'read 3']))
  // The socket is on, and numbers the same words otherwise.
  wire.ended.length = 0
  takeCloudOff(false)
  await vi.waitFor(() => expect(wire.from.s4).toEqual([0, 0]))
  expect(wire.ended).toContain('s4')
  give([1, 2, 3, 4, 5].map((seq) => ({ seq, at, event: { kind: 'user', text: `live ${seq}` } })))
  await vi.waitFor(() => expect(texts()).toEqual(['live 1', 'live 2', 'live 3', 'live 4', 'live 5']))
})

it('a server that says all of a session again changes nothing on the page, and what did change shows', async () => {
  Object.assign(wire, { push: nobody, row: { state: 'running', openPrompts: 1 }, ends: 'running', open: ['r1'] })
  renderToString(createElement(() => (useLive('s9', (s) => s.rows), null)))
  await watched()
  const at = new Date(0).toISOString()
  const push = (event: string, payload: object) => wire.push({ kind: 'push', push: { event, payload: { session: 's9', ...payload } } } as unknown as WatchItem<SessionPush>)
  const all = (over = {}) => ({
    head: 2, turn: { id: 't1', startedAt: at, state: 'needsYou' }, partials: [{ id: 'i1', kind: 'text', text: 'I look at the oven first. ' }],
    prompts: [{ requestId: 'r1', kind: 'permission', options: [{ decision: 'allow' }] }], queue: [{ turn: 't2', text: 'and then', queuedAt: at, held: false }],
    requests: [{ id: 'q1', kind: 'startSession' }], actions: [{ id: 'a1' }], ...over,
  })
  push('sessionEvents', { events: [{ seq: 1, at, event: { kind: 'user', text: 'go on' } }, { seq: 2, at, turn: 't1', event: { kind: 'turnStart', turnId: 't1' } }] })
  push('sessionLive', all())
  await vi.waitFor(() => expect(liveNow('s9')).toMatchObject({ prompts: [{ requestId: 'r1' }], queue: [{ turn: 't2' }], actions: [{ id: 'a1' }] }))
  await new Promise((done) => setTimeout(done, 600))
  const was = { ...liveNow('s9')! }
  push('sessionLive', all())
  await new Promise((done) => setTimeout(done, 100))
  const now = liveNow('s9')!
  for (const part of ['rows', 'settled', 'prompts', 'queue', 'requests', 'actions', 'turn', 'status'] as const) expect(now[part], part).toBe(was[part])
  // The machine is gone, and with it the question.
  wire.open = []
  push('sessionLive', all({ prompts: [], queue: [{ turn: 't2', text: 'and then', queuedAt: at, held: true }] }))
  await vi.waitFor(() => expect(liveNow('s9')).toMatchObject({ prompts: [], queue: [{ turn: 't2', held: true }] }))
  expect(liveNow('s9')!.actions).toBe(was.actions)
})
