import { expect, it } from 'vitest'
import type { Background, BackgroundWork } from '@shared/nexus-kit/protocol/types'
import { checkedWords, SHOWN, until, wakeWords, workOf } from './peek'

const MIN = 60_000
const at = (ms: number) => new Date(ms).toISOString()
const work = (kind: string, title: string, startedAt: number | undefined, waits = true): BackgroundWork => ({ kind, title, startedAt: startedAt === undefined ? null : at(startedAt), waits })
const background = (work: BackgroundWork[], sessions: string[] = [], change: Partial<Background> = {}): Background => ({
  waits: work.some((one) => one.waits) || sessions.length > 0,
  waiting: work.filter((one) => one.waits).length + sessions.length,
  running: work.filter((one) => !one.waits).length,
  work,
  sessions,
  ...change,
})

it('names each thing the agent waits on, newest first, with how long it ran', () => {
  const now = 10 * MIN
  const bg = background([work('agent', 'Explore the repo', 6 * MIN), work('shell', 'cargo test\n--locked', now - 1000), work('shell', '', undefined)], ['child'])
  const { waiting, running } = workOf(bg, now, (id) => (id === 'child' ? 'Fix CI' : undefined))
  expect(waiting.lines.map((line) => [line.text, line.meta])).toEqual([
    ['Waits on “Fix CI”', 'subsession'],
    ['A command', ''],
    ['cargo test', '<1m'],
    ['Explore the repo', 'sub-agent · 4m'],
  ])
  expect(waiting.more).toBe(0)
  expect(running.lines).toEqual([])
})

it('lists four, then counts the rest, also past the twenty the server sends', () => {
  const bg = background(Array.from({ length: 7 }, (_, i) => work('shell', `job ${i}`, 0)))
  const { waiting } = workOf(bg, 0, () => undefined)
  expect([waiting.lines.length, waiting.more, waiting.lines[0]!.text]).toEqual([SHOWN, 3, 'job 6'])
  expect(workOf({ ...bg, waiting: 31 }, 0, () => undefined).waiting.more).toBe(27)
})

it('keeps a dev server apart from what the agent waits on', () => {
  const { waiting, running } = workOf(background([work('shell', 'cargo test', 0), work('shell', 'npm run dev', 0, false)]), 0, () => undefined)
  expect(waiting.lines.map((line) => line.text)).toEqual(['cargo test'])
  expect(running.lines.map((line) => line.text)).toEqual(['npm run dev'])
})

it('says when it wakes, rounded up to the minute', () => {
  expect(until(1, 0)).toBe('in 1m')
  expect(until(18 * MIN + 1, 0)).toBe('in 19m')
  expect(until(60 * MIN, 0)).toBe('in 1h')
  expect(until(65 * MIN, 0)).toBe('in 1h 5m')
  expect(until(0, 0)).toBeUndefined()
  expect(wakeWords(10 * MIN, 0, () => '14:32')).toBe('Wakes at 14:32 · in 10m')
  expect(wakeWords(10 * MIN, 10 * MIN, () => '14:32')).toBe('Wakes now')
})

it('says when the pull request was read', () => {
  expect(checkedWords(0, 30_000)).toBe('Checked just now')
  expect(checkedWords(0, 5 * MIN)).toBe('Checked 5m ago')
})
