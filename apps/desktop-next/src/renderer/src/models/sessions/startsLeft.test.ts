import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { turnOfKey } from '@shared/nexus-agent/words'

// A page that is loaded again while a conversation with Nexus starts.

const nexus = vi.hoisted(() => ({ turns: [] as string[], away: false, calls: [] as string[] }))
vi.mock('@/services/core', async (original) => ({
  ...(await original<object>()),
  core: () => ({
    call: async (name: string) => {
      nexus.calls.push(name)
      if (nexus.away) throw new Error('away')
      if (name === 'listSessions') return { rows: [{ id: 'c-1', updatedAt: '2026-12-25T10:00:00Z' }] }
      return { head: nexus.turns.length, events: nexus.turns.map((turn, n) => ({ seq: n + 1, turn, event: { kind: 'user' } })) }
    },
  }),
}))
vi.mock('./leavingStarts', () => ({ byHere: () => false, byWindow: () => ({ by: 'gone', at: Date.now() }), windowThere: async () => false }))

const { arrivedAs, dropBegun, isFresh, keepBegun, startNow, useStarts } = await import('./starts')
/** The look is loaded only when there is such a start. */
const begin = async () => {
  const id = keepBegun({ text: 'What now?', server: 'nexus', chat: true, sent: { by: 'core', args: { project: '', text: 'What now?', idempotencyKey: 'key-1' } } })
  await vi.dynamicImportSettled()
  return id
}

beforeEach(() => {
  vi.useFakeTimers()
  Object.assign(nexus, { turns: [], away: false, calls: [] })
  for (const id of Object.keys(useStarts.getState())) dropBegun(id)
})
afterEach(() => vi.useRealTimers())

it('a question that Nexus has goes on in its conversation, and nothing is sent', async () => {
  const id = await begin()
  await vi.advanceTimersByTimeAsync(4_000)
  expect(startNow(id)?.session).toBeUndefined()
  // Nexus reads its conversations a moment later.
  nexus.turns = ['k0', turnOfKey('key-1')]
  await vi.advanceTimersByTimeAsync(4_000)
  expect(arrivedAs(id)).toBe('c-1')
  // This window has not read it yet.
  expect(isFresh('c-1')).toBe(false)
  expect(new Set(nexus.calls)).toEqual(new Set(['listSessions', 'listSessionEvents']))
})

it.each([['has another question', false], ['cannot say', true]])('the person decides when Nexus %s', async (_, away) => {
  Object.assign(nexus, { away, turns: [turnOfKey('key-2')] })
  const id = await begin()
  await vi.advanceTimersByTimeAsync(30_000)
  expect(startNow(id)).toMatchObject({ failed: { unsure: true, words: expect.stringContaining("won't start a second one") } })
  expect(startNow(id)?.session).toBeUndefined()
  expect(nexus.calls).not.toContain('createSession')
})
