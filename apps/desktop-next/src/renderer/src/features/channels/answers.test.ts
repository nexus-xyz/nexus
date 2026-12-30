import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { Delivery, ThreadSession } from '@shared/threadPlans'
import { resetScope } from '@/models/scope'
import { queryClient } from '@/services/query'
import { followAnswers, useAnswerErrors } from './answers'

const { deliver, refresh } = vi.hoisted(() => ({
  deliver: vi.fn<(method: string, body: { root: string }) => Promise<Delivery>>(),
  refresh: vi.fn(),
}))
vi.mock('@/services/platform', () => ({ call: deliver }))
vi.mock('./board', () => ({ refresh }))

const link: ThreadSession = { root: 'r1', id: 's1', pending: true, cards: ['c1'], working: ['c1'] }
const ready: Delivery = { status: 'ready', session: { ...link, pending: false, working: [] } }
const key = ['board', 'session', link.root]

beforeEach(() => {
  vi.useFakeTimers()
  deliver.mockReset()
  refresh.mockReset()
})
afterEach(() => {
  resetScope()
  vi.useRealTimers()
})

it('follows once per root and reads the edited answer as soon as the feed has it', async () => {
  deliver.mockResolvedValueOnce({ status: 'waiting', session: link }).mockResolvedValueOnce(ready)
  followAnswers(link)
  followAnswers({ ...link })
  await vi.advanceTimersByTimeAsync(1999)
  expect(deliver).toHaveBeenCalledOnce()
  expect(refresh).not.toHaveBeenCalled()
  await vi.advanceTimersByTimeAsync(1)
  expect(deliver.mock.calls).toEqual([['board.answers', { root: 'r1' }], ['board.answers', { root: 'r1' }]])
  expect(refresh).toHaveBeenCalledWith('thread', 'r1')
  expect(queryClient.getQueryData(key)).toEqual(ready.session)
  await vi.advanceTimersByTimeAsync(60_000)
  expect(deliver).toHaveBeenCalledTimes(2)
})

it('stops a pending check on a live edit and ignores late results from the old account', async () => {
  deliver.mockResolvedValueOnce({ status: 'waiting', session: link })
  followAnswers(link)
  await vi.advanceTimersByTimeAsync(1)
  followAnswers(ready.session)
  await vi.advanceTimersByTimeAsync(10_000)
  expect(deliver).toHaveBeenCalledOnce()
  deliver.mockResolvedValueOnce(ready)
  followAnswers(link)
  resetScope()
  await vi.advanceTimersByTimeAsync(1)
  expect(queryClient.getQueryData(key)).toBeUndefined()
  expect(refresh).not.toHaveBeenCalled()
})

it('never requests history for readers and rejects a changed session receipt', async () => {
  followAnswers({ ...link, id: null })
  expect(deliver).not.toHaveBeenCalled()
  deliver.mockResolvedValueOnce({ ...ready, session: { ...ready.session, id: 's2' } })
  followAnswers(link)
  await vi.advanceTimersByTimeAsync(1)
  expect(refresh).not.toHaveBeenCalled()
  expect(queryClient.getQueryData(key)).toBeUndefined()
  expect(useAnswerErrors.getState().r1).toMatch(/access/)
})

it('bounds failed reads and lets the starter retry delivery without resending', async () => {
  deliver.mockRejectedValue(new Error('unavailable'))
  followAnswers(link)
  await vi.advanceTimersByTimeAsync(30_000)
  expect(deliver).toHaveBeenCalledTimes(4)
  expect(useAnswerErrors.getState().r1).toMatch(/Retry/)
  deliver.mockResolvedValueOnce(ready)
  followAnswers(link, true)
  await vi.advanceTimersByTimeAsync(1)
  expect(deliver).toHaveBeenLastCalledWith('board.answers', { root: 'r1' })
  expect(useAnswerErrors.getState().r1).toBeUndefined()
  expect(refresh).toHaveBeenCalledOnce()
})
