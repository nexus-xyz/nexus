import { afterEach, beforeEach, expect, test, vi } from 'vitest'

const server = vi.hoisted(() => ({ turns: {} as Record<string, object | string>, state: 'running', asked: [] as string[] }))
vi.mock('@/services/core', () => ({
  newKey: () => 'k',
  core: () => ({
    hello: () => undefined,
    status: () => ({ kind: 'up' }),
    statusChanges: () => () => {},
    call: async (name: string, { turn }: { turn: string }) => {
      if (name === 'getSession') return { row: { state: server.state } }
      server.asked.push(turn)
      const answer = server.turns[turn]
      if (typeof answer === 'string') throw Object.assign(new Error(answer), { code: answer })
      return { id: turn, ...answer }
    },
  }),
}))

import { settle } from './waitedFate'
import { dropWaited, endWaited, keepWaited, seesQueue, unsentIn, useWaited } from './waited'

const never = () => (useWaited.getState().s1 ?? []).filter((one) => one.never).map(({ text }) => text)
const all = () => (useWaited.getState().s1 ?? []).map(({ text }) => text)
const RAN = { state: 'done', startedAt: '2026-12-25T10:00:00Z' }
const CUT = { state: 'interrupted' }

beforeEach(() => {
  vi.useFakeTimers()
  Object.assign(server, { turns: {}, state: 'running', asked: [] })
  for (const turn of ['a', 'b']) keepWaited('s1', { turn, text: `words ${turn}` })
})
afterEach(async () => {
  await vi.advanceTimersByTimeAsync(120_000)
  useWaited.put('s1', undefined)
  vi.useRealTimers()
})
const queue = async (...turns: string[]) => (seesQueue('s1', turns.map((turn) => ({ turn, text: `words ${turn}` }))), vi.advanceTimersByTimeAsync(4_000))

test('a session that ends gives back what never ran, and not what did', async () => {
  Object.assign(server, { state: 'failed', turns: { a: RAN, b: CUT } })
  await queue()
  expect(never()).toEqual(['words b'])
  expect(all()).toEqual(['words b'])
})
test('what waits is not asked about, and what started is let go', async () => {
  await queue('a', 'b')
  expect(server.asked).toEqual([])
  dropWaited('s1', 'a')
  expect(all()).toEqual(['words b'])
})
test('one that another device took away is let go while the session lives', async () => {
  server.turns = { a: CUT }
  await queue('b')
  expect(all()).toEqual(['words b'])
})
test('a server that forgot the message after the session ended does not take the words', async () => {
  Object.assign(server, { state: 'stopped', turns: { a: 'turn_not_found', b: 'turn_not_found' } })
  await queue()
  expect(never()).toEqual(['words a', 'words b'])
})
test('no answer keeps the words, says nothing yet, and is asked again later', async () => {
  Object.assign(server, { state: 'failed', turns: { a: 'unavailable', b: 'unavailable' } })
  await queue()
  expect([all().length, never().length]).toEqual([2, 0])
  server.turns = { a: CUT, b: CUT }
  await vi.advanceTimersByTimeAsync(60_000)
  await queue()
  expect(never().length).toBe(2)
})
test('one that leaves the queue while another is asked about is asked about too', async () => {
  seesQueue('s1', [{ turn: 'a', text: 'words a' }])
  Object.assign(server, { state: 'failed', turns: { a: CUT, b: CUT } })
  await vi.advanceTimersByTimeAsync(1_000)
  seesQueue('s1', [])
  await vi.advanceTimersByTimeAsync(8_000)
  expect(never()).toEqual(['words a', 'words b'])
})
test('a queue that still has them after the end shows them itself', async () => {
  Object.assign(server, { state: 'failed', turns: { a: CUT, b: CUT } })
  await queue()
  expect(never().length).toBe(2)
  await queue('a', 'b')
  expect(never()).toEqual([])
})
test('what the server of a failed session still holds is only to read, whoever holds it, and does not come back once moved', async () => {
  const there = ['a', 'b', 'c'].map((turn) => ({ turn, text: `words ${turn}`, held: true, heldBy: 'engine' }))
  const shown = () => unsentIn(useWaited.getState().s1 ?? [], there).map(({ text }) => text)
  Object.assign(server, { state: 'failed', turns: { a: CUT, b: CUT } })
  await queue('a', 'b', 'c')
  expect(shown()).toEqual(['words a', 'words b', 'words c'])
  endWaited('s1', 'a', true)
  endWaited('s1', 'c', true)
  await queue('a', 'b', 'c')
  expect(shown()).toEqual(['words b'])
  expect(JSON.stringify(useWaited.getState().s1)).not.toContain('words a')
})
test('an ended session is asked about at once, and again until the server has said it of each', async () => {
  Object.assign(server, { state: 'failed', turns: { a: 'unavailable', b: { state: 'queued' } } })
  let known = false
  void settle('s1', ['a', 'b'], new AbortController().signal).then(() => (known = true))
  await vi.advanceTimersByTimeAsync(0)
  // What still waits there never runs. Of the other nothing is known.
  expect([never(), known]).toEqual([['words b'], false])
  server.turns.a = RAN
  await vi.advanceTimersByTimeAsync(5_000)
  expect([all(), known]).toEqual([['words b'], true])
})
test('one that still waits in a session that lives is not given back', async () => {
  server.turns = { a: { state: 'queued' }, b: RAN }
  await queue()
  expect([all(), never()]).toEqual([['words a'], []])
})
