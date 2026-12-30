import { expect, it } from 'vitest'
import { allLimits, limitWords, modelLimit, planLimits, readBefore, tightest } from './limits'

const NOW = new Date(2026, 11, 14, 12).getTime()
const at = (hours: number) => new Date(NOW + hours * 3_600_000).toISOString()
const limit = (label: string, usedPercent: number, hours: number, more = {}) => ({ label, usedPercent, resetsAt: at(hours), ...more })

it('says what is used, with a short and a whole reset', () => {
  const [hours, week] = planLimits([limit('Session', 11, 5), limit('Weekly', 88, 74)], NOW)
  expect(hours).toMatchObject({ name: '5 hours', left: 89, used: 11, low: false, back: '5:00 PM', resets: 'today at 5:00 PM' })
  expect(week).toMatchObject({ name: 'Week', left: 12, used: 88, low: true, back: 'Thu', resets: 'Thu at 2:00 PM' })
  expect(limitWords(week!)).toBe('88% used, resets Thu at 2:00 PM')
  expect(planLimits([limit('Weekly', 1, 24 * 9)], NOW)[0]!.back).toBe('Dec 23')
})

it('calls it used up only when nothing is left', () => {
  const left = (usedPercent: number) => planLimits([{ label: 'Weekly', usedPercent }], NOW)[0]
  expect([left(99.8)!.left, left(100)!.left, left(130)!.left, left(-4)!.left, left(NaN)]).toEqual([1, 0, 0, 100, undefined])
  expect([left(99.8)!.used, left(100)!.used, left(130)!.used, left(-4)!.used]).toEqual([99, 100, 100, 0])
  expect(limitWords(left(99.8)!)).toBe('99% used')
  expect(limitWords(left(100)!)).toBe('Used up')
})

it('drops a limit that was reset since it was read', () => {
  expect(planLimits([limit('Session', 100, -1), limit('Weekly', 40, 9)], NOW).map(({ name }) => name)).toEqual(['Week'])
  expect(planLimits(undefined, NOW)).toEqual([])
})

it('keeps the limit of one model with that model', () => {
  const limits = [limit('Weekly', 40, 74), limit('Weekly · Fable', 92, 74, { models: ['fable'] })]
  expect(planLimits(limits, NOW)).toHaveLength(1)
  expect(allLimits([limits[1]!, limits[0]!], NOW).map(({ name }) => name)).toEqual(['Week', 'Week · Fable'])
  expect(modelLimit(limits, { id: 'claude-fable-5-2', name: 'Fable 5.2' }, NOW)).toMatchObject({ name: 'Week · Fable', left: 8, low: true })
  expect(modelLimit(limits, { id: 'claude-opus-5-6', name: 'Opus 5.6' }, NOW)).toBeUndefined()
})

it('takes the limit that ends first, and of two used-up ones the last to reset', () => {
  const first = (...of: ReturnType<typeof limit>[]) => tightest(planLimits(of, NOW))?.name
  expect(first(limit('Session', 20, 2), limit('Weekly', 91, 50))).toBe('Week')
  expect(first(limit('Weekly', 100, 50), limit('Session', 100, 2))).toBe('Week')
  expect(first()).toBeUndefined()
})

it('says when old numbers were read', () => {
  expect(readBefore(at(-0.1), NOW)).toBeUndefined()
  expect(readBefore(undefined, NOW)).toBeUndefined()
  expect(readBefore(at(-3), NOW)).toBe('3 hours ago')
  expect([readBefore(at(-0.75), NOW), readBefore(at(-1.1), NOW), readBefore(at(-50), NOW)]).toEqual(['45 minutes ago', '1 hour ago', '2 days ago'])
})
