import { expect, it } from 'vitest'
import { nextOf, runsAt, stateOf } from './routineWords'

it('names the clock only when it is not this one', () => {
  const times = { at: '09:00', days: [1, 2, 3, 4, 5], timezone: 'Europe/Madrid' }
  expect(runsAt(times, 'Europe/Madrid')).toBe('Weekdays at 09:00')
  expect(runsAt(times, 'UTC')).toBe('Weekdays at 09:00, Europe/Madrid time')
  expect(runsAt({ everySeconds: 10_800, timezone: 'UTC' }, 'Europe/Madrid')).toBe('Every 3 hours')
})

it('says the next run by its day, also over the end of a month', () => {
  const now = new Date(2026, 11, 31, 20).getTime()
  const at = (day: number, hour: number) => new Date(2026, 11, day, hour).toISOString()
  expect([at(31, 22), at(32, 9), at(33, 9), at(31, 19)].map((one) => nextOf(one, now))).toEqual(['Today, 22:00', 'Tomorrow, 09:00', 'Sat, Jan 2, 09:00', 'Now'])
})

it('puts a failed run before when the next one is', () => {
  const routine = { id: 'r2', title: '', prompt: '', said: '', times: { everySeconds: 600, timezone: 'UTC' }, since: '', paused: true }
  expect(stateOf({ ...routine, last: { at: '', outcome: 'failed', asks: 0 } }, 0)).toEqual({ text: 'Last run failed', bad: true })
  expect(stateOf(routine, 0).text).toBe('Paused')
})
