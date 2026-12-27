import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { countAtWork, type Row, stopAll } from './atWork'

beforeEach(() => void vi.useFakeTimers())
afterEach(() => void vi.useRealTimers())

const run = async <T>(work: Promise<T>) => {
  await vi.runAllTimersAsync()
  return work
}
/** An engine: `busy` can change, and a change is what `updatedAt` says. */
function engine(...ids: string[]) {
  const rows = new Map<string, Row>()
  const set = (id: string, busy: boolean, parent: string | null = null) => void rows.set(id, { id, busy, parent, updatedAt: new Date().toISOString() })
  for (const id of ids) set(id, true)
  return { set, look: () => Promise.resolve([...rows.values()]) }
}

it('stops again what begins again after the stop', async () => {
  const { look, set } = engine('a', 'b')
  let first = true
  const stop = vi.fn((id: string) => {
    set(id, false)
    // The message that was on its way to the agent.
    if (id === 'a' && first) setTimeout(() => set('a', true), 400)
    if (id === 'a') first = false
    return Promise.resolve()
  })
  expect(await run(stopAll(look, stop))).toEqual({ sessions: 2, sent: 3, left: 0 })
  expect(stop.mock.calls).toEqual([['a'], ['b'], ['a']])
  expect((await look()).some(({ busy }) => busy)).toBe(false)
})

it('counts and stops one between two turns, which the engine says does nothing', async () => {
  const { look, set } = engine()
  set('a', false)
  setTimeout(() => set('a', true), 400)
  expect(await run(countAtWork(look))).toBe(1)
  set('a', false)
  setTimeout(() => set('a', true), 400)
  const stop = vi.fn((id: string) => (set(id, false), Promise.resolve()))
  expect(await run(stopAll(look, stop))).toEqual({ sessions: 1, sent: 1, left: 0 })
})

it('counts none at once when nothing happened lately, and none that another one started', async () => {
  const { look, set } = engine()
  set('a', false)
  vi.advanceTimersByTime(60_000)
  set('child', true, 'a')
  expect(await countAtWork(look)).toBe(0)
})

it('leaves alone what starts meanwhile and was not at work', async () => {
  const { look, set } = engine('a')
  const stop = vi.fn((id: string) => (set(id, false), set('new', true), Promise.resolve()))
  expect(await run(stopAll(look, stop))).toEqual({ sessions: 1, sent: 1, left: 0 })
  expect(stop.mock.calls).toEqual([['a']])
})

it('ends in time with an agent that does not stop, and at once when none works', async () => {
  const begun = Date.now()
  expect(await run(stopAll(engine('deaf').look, () => Promise.resolve()))).toMatchObject({ sessions: 1, left: 1 })
  expect(Date.now() - begun).toBeLessThan(5_000)
  const stop = vi.fn()
  expect(await stopAll(engine().look, stop)).toEqual({ sessions: 0, sent: 0, left: 0 })
  expect(stop).not.toHaveBeenCalled()
})
