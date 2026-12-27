import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { countAtWork, type Row } from './atWork'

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

it('counts one between two turns, which the engine says does nothing', async () => {
  const { look, set } = engine()
  set('a', false)
  setTimeout(() => set('a', true), 400)
  expect(await run(countAtWork(look))).toBe(1)
})

it('counts none at once when nothing happened lately, and none that another one started', async () => {
  const { look, set } = engine()
  set('a', false)
  vi.advanceTimersByTime(60_000)
  set('child', true, 'a')
  expect(await countAtWork(look)).toBe(0)
})
