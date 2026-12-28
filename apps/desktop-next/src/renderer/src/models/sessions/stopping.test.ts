import { afterEach, beforeEach, expect, it, vi } from 'vitest'

let turn: { startedAt: string } | undefined
const notify = vi.fn()
vi.mock('./live', () => ({ liveNow: () => ({ turn }) }))
vi.mock('@/models/notices', () => ({ notify: (...args: unknown[]) => notify(...args) }))
const { CONFIRM, endStopping, isStopping, setStopping } = await import('./stopping')

beforeEach(() => {
  vi.useFakeTimers()
  notify.mockClear()
  turn = { startedAt: '2026-12-25T08:00:00Z' }
})
afterEach(() => (endStopping('s'), vi.useRealTimers()))

it('is about the turn that ran, and not the next one', () => {
  setStopping('s')
  expect(isStopping('s')).toBe(true)
  turn = { startedAt: '2026-12-25T08:05:00Z' }
  expect(isStopping('s')).toBe(false)
  vi.advanceTimersByTime(CONFIRM)
  expect(notify).not.toHaveBeenCalled()
})

it('says so when the turn still runs after two minutes, and Stop works again', () => {
  setStopping('s')
  vi.advanceTimersByTime(CONFIRM - 1)
  expect(notify).not.toHaveBeenCalled()
  vi.advanceTimersByTime(1)
  expect(notify).toHaveBeenCalledOnce()
  expect(isStopping('s')).toBe(false)
})

it('a refused stop lets the person press again', () => {
  setStopping('s')
  endStopping('s')
  expect(isStopping('s')).toBe(false)
  vi.advanceTimersByTime(CONFIRM)
  expect(notify).not.toHaveBeenCalled()
})
