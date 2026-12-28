import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { MOMENT, OpenQuestions } from './questions'

const row = (openPrompts: number, state = 'running') => ({ state, openPrompts }) as SessionRow
const [one, two] = [{ requestId: 'r1' }, { requestId: 'r2' }]
const setup = (...has: string[]) => {
  const server = { has, asked: 0, fails: false }
  const changed = vi.fn()
  const questions = new OpenQuestions(() => (server.asked++, server.fails ? Promise.reject(new Error('away')) : Promise.resolve([...server.has])), changed)
  return { server, changed, questions }
}
beforeEach(() => void vi.useFakeTimers())
afterEach(() => void vi.useRealTimers())

it('a new question shows at once and all the time when its row comes a moment later', async () => {
  const { server, questions } = setup('r1')
  const old = row(0)
  expect(questions.still([one], old)).toEqual([one])
  await vi.advanceTimersByTimeAsync(MOMENT / 2)
  expect(questions.still([one], old)).toEqual([one])
  expect(questions.still([one], row(1))).toEqual([one])
  await vi.advanceTimersByTimeAsync(MOMENT * 20)
  expect(questions.still([one], row(1))).toEqual([one])
  expect(server.asked).toBe(0)
})

it('a new question shows when its row came a moment before it, and when an older row comes after it', async () => {
  const { questions } = setup('r1', 'r2')
  // The row counts it already, and there is nothing to show yet.
  expect(questions.still([], row(1))).toEqual([])
  expect(questions.still([one], row(1))).toEqual([one])
  // One was answered and the next came. The row in between says none.
  const between = row(0)
  expect(questions.still([two], between)).toEqual([two])
  await vi.advanceTimersByTimeAsync(MOMENT * 2)
  expect(questions.still([two], between)).toEqual([two])
  expect(questions.still([two], row(1))).toEqual([two])
})

it('one that comes while the server is asked is not judged by that answer', async () => {
  const { server, changed, questions } = setup()
  const none = row(0)
  questions.still([one], none)
  await vi.advanceTimersByTimeAsync(MOMENT)
  expect(changed).toHaveBeenCalledOnce()
  server.has = ['r2']
  expect(questions.still([one, two], none)).toEqual([two])
  await vi.advanceTimersByTimeAsync(MOMENT * 2)
  expect(questions.still([one, two], none)).toEqual([two])
})

it('hides one that the server has no more, for a row that counts none, failed or stopped', async () => {
  for (const says of [row(0), row(1, 'failed'), row(1, 'stopped')]) {
    const { questions } = setup()
    expect(questions.still([one], says)).toEqual([one])
    await vi.advanceTimersByTimeAsync(MOMENT)
    expect(questions.still([one], says)).toEqual([])
  }
})

it('keeps one of a machine that sleeps, and asks nothing', async () => {
  const { server, questions } = setup()
  questions.still([one], row(1))
  await vi.advanceTimersByTimeAsync(MOMENT * 60)
  expect(questions.still([one], row(1))).toEqual([one])
  expect(server.asked).toBe(0)
})

it('keeps it while the server does not answer, and asks again', async () => {
  const { server, questions } = setup()
  server.fails = true
  const none = row(0)
  questions.still([one], none)
  await vi.advanceTimersByTimeAsync(MOMENT * 5)
  expect(questions.still([one], none)).toEqual([one])
  server.fails = false
  await vi.advanceTimersByTimeAsync(MOMENT * 10)
  expect(questions.still([one], none)).toEqual([])
})
