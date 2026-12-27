import { expect, test } from 'vitest'
import { snoozePresets, wakeText } from './snooze'

const local = (day: number, hour: number) => new Date(2026, 11, day, hour).getTime()
const labels = (now: number) => snoozePresets(now).map(({ label }) => label)

test('tonight is offered until it is less than an hour away', () => {
  expect(labels(local(23, 10))).toEqual(['For 1 hour', 'Until tonight', 'Until tomorrow morning', 'Until next week'])
  expect(labels(local(23, 18))).toEqual(['For 1 hour', 'Until tomorrow morning', 'Until next week'])
})

test('next week is the next Monday, a week on from a Monday', () => {
  // 2026-12-21 is a Monday.
  expect(snoozePresets(local(21, 10)).at(-1)!.at).toBe(local(28, 9))
  // On a Sunday that is tomorrow morning, which is offered once.
  expect(labels(local(27, 10))).toEqual(['For 1 hour', 'Until tonight', 'Until tomorrow morning'])
})

test('a wake time names its day when it is not today', () => {
  expect(wakeText(local(23, 19), local(23, 10))).toBe('7:00 PM')
  expect(wakeText(local(24, 9), local(23, 10))).toBe('tomorrow, 9:00 AM')
  expect(wakeText(local(28, 9), local(23, 10))).toBe('Mon, Dec 28, 9:00 AM')
})
