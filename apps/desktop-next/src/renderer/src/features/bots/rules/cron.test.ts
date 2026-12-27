import { describe, expect, it } from 'vitest'
import { CronError, cronWords, nextRuns, parseCron, runsPerHour, stamp, wallOf } from './cron'
import { checked, draftOfSchedule, lineOf, newSchedule, readingOf, scheduleOf, switched } from './schedule'

const wall = (text: string) => Date.parse(`${text.replace(' ', 'T')}:00Z`)
const words = (line: string) => cronWords(parseCron(line))
const wrong = (run: () => unknown): [string | undefined, string] => {
  try {
    run()
  } catch (error) {
    if (error instanceof CronError) return [error.part, error.message]
  }
  throw new Error("it wasn't refused")
}

describe('a cron line', () => {
  it.each([
    ['0 9 * * 1-5', 'Weekdays at 09:00'],
    ['30 16 * * 1,4', 'Mon and Thu at 16:30'],
    ['5 4 * * 0', 'Sundays at 04:05'],
    ['0 9 * * *', 'Every day at 09:00'],
    ['0 9,17 * * 6,0', 'Weekends at 09:00 and 17:00'],
    ['*/15 * * * *', 'Every 15 minutes'],
    ['0 * * * *', 'Every hour'],
    ['7 * * * 1-5', 'Every hour, 7 min past on weekdays'],
    ['0 */2 * * *', 'Every 2 hours'],
    ['0 10 1 * *', 'Monthly on day 1 at 10:00'],
    ['0 9 1 * 1', 'On day 1, or on Mondays at 09:00'],
    ['30 8-18/2 * * 1-5', 'Weekdays, 6 times a day, 08:30 to 18:30'],
    ['0 0 * 1 1', 'Mondays at 00:00 in Jan'],
    ['* * * * *', 'Every minute'],
    ['0 9 * * 7', 'Sundays at 09:00'],
  ])('%s reads "%s"', (line, said) => expect(words(line)).toBe(said))

  it.each([
    ['0 9 * * MON-FRI', '0 9 * * 1-5'],
    ['0 0 * jan,Jul sun', '0 0 * 1,7 0'],
    ['@daily', '0 0 * * *'],
    ['  0   9 * *  1-5 ', '0 9 * * 1-5'],
  ])('%s is sent as %s', (typed, line) => expect(parseCron(typed).line).toBe(line))

  it('names the part to fix', () => {
    expect(wrong(() => parseCron('0 25 * * 1-5'))).toEqual(['hour', "The hour can't be 25. Use 0 to 23."])
    expect(wrong(() => parseCron('0 9 * *'))).toEqual([undefined, 'A cron expression has 5 parts: minute, hour, day, month, weekday. This one has 4.'])
    expect(wrong(() => parseCron('0 9 30 2 *'))).toEqual(['day', 'Day 30 never comes in Feb.'])
    for (const [line, part] of [['0 9 * * 1#1', 'weekday'], ['0 9 L * *', 'day'], ['*/0 * * * *', 'minute'], ['0 18-9 * * *', 'hour'], ['1-2-3 * * * *', 'minute'], ['', undefined]] as const) expect(wrong(() => parseCron(line))[0]).toBe(part)
    // Either day field may match.
    expect(parseCron('0 9 30 2 1').line).toBe('0 9 30 2 1')
  })

  it('runs by the clock on the wall', () => {
    const now = wall('2026-12-15 10:42')
    const next = (line: string, count: number) => nextRuns(parseCron(line), now, count).map((run) => stamp(run, now))
    expect(next('0 9 * * 1-5', 3)).toEqual(['Wed, Dec 16, 09:00', 'Thu, Dec 17, 09:00', 'Fri, Dec 18, 09:00'])
    expect(next('30 8-18/2 * * 1-5', 2)).toEqual(['Today 12:30', 'Today 14:30'])
    expect(nextRuns(parseCron('0 9 29 2 *'), now, 1)).toEqual([wall('2028-02-29 09:00')])
    expect(next('15 6 1 1 *', 1)).toEqual(['Fri, Jan 1 2027, 06:15'])
    expect([runsPerHour(parseCron('* * * * *')), runsPerHour(parseCron('*/15 9-17 * * *'))]).toEqual([60, 4])
  })

  it('knows the clock of a zone, and that it does not know one', () => {
    expect(wallOf(Date.parse('2026-12-15T23:30:00Z'), 'Asia/Tokyo')).toBe(wall('2026-12-16 08:30'))
    expect(wallOf(0, 'Mars/Base')).toBeUndefined()
  })
})

describe('the schedule editor', () => {
  const base = newSchedule('Europe/Lisbon')
  it('writes one line in each mode', () => {
    expect(lineOf(base)).toBe('0 9 * * 1-5')
    expect(lineOf({ ...base, days: Array(7).fill(true), at: '16:30' })).toBe('30 16 * * *')
    expect(lineOf({ ...base, mode: 'monthly', dayOfMonth: 31 })).toBe('0 9 31 * *')
    expect([15, 60, 180].map((every) => lineOf({ ...base, mode: 'hourly', every }))).toEqual(['*/15 * * * *', '0 * * * *', '0 */3 * * *'])
  })
  it('says what to fix, and holds the bot to its runs an hour', () => {
    expect(wrong(() => checked({ ...base, days: Array(7).fill(false) }, 20))[1]).toBe('Pick at least one day.')
    for (const at of ['9am', '', '24:00', '12:60', '12:00:00']) expect(wrong(() => checked({ ...base, at }, 20))[1]).toBe('Write the time as 09:00.')
    expect(wrong(() => checked({ ...base, mode: 'cron', cron: '*/2 * * * *' }, 20))).toEqual(['minute', 'That runs 30 times an hour. This bot can run 20.'])
    expect(checked({ ...base, mode: 'cron', cron: '*/3 * * * *' }, 20).line).toBe('*/3 * * * *')
  })
  it('starts Cron from the friendly line, and sends names as numbers', () => {
    const cron = switched({ ...base, at: '08:15' }, 'cron')
    expect(cron.cron).toBe('15 8 * * 1-5')
    expect(scheduleOf({ ...cron, cron: '0 9 * * MON' }, 20)).toEqual({ cron: '0 9 * * 1', timezone: 'Europe/Lisbon' })
  })
  it('opens a saved schedule in the mode that wrote it', () => {
    const open = (cron: string) => draftOfSchedule({ cron, timezone: 'UTC' })
    expect(open('30 16 * * 1,4')).toMatchObject({ mode: 'days', at: '16:30', days: [false, true, false, false, true, false, false] })
    expect(open('0 10 1 * *')).toMatchObject({ mode: 'monthly', dayOfMonth: 1 })
    expect(open('0 */2 * * *')).toMatchObject({ mode: 'hourly', every: 120 })
    expect(open('30 8-18/2 * * 1-5')).toMatchObject({ mode: 'cron', cron: '30 8-18/2 * * 1-5' })
    // It would save another line.
    expect(open('0 9 * * 1,2,3,4,5').mode).toBe('cron')
    expect(draftOfSchedule({ everySeconds: 3600, timezone: 'UTC' })).toMatchObject({ mode: 'hourly', every: 60, cron: '0 * * * *' })
  })
  it('lists three runs when it knows the clock', () => {
    expect(readingOf(base, 20, wall('2026-12-15 10:42'))).toEqual({ title: 'Weekdays at 09:00', next: 'Next: Wed, Dec 16, 09:00 · Thu, Dec 17, 09:00 · Fri, Dec 18, 09:00' })
    expect(readingOf(base, 20, undefined)).toEqual({ title: 'Weekdays at 09:00', next: '' })
    expect(readingOf({ ...base, at: 'x' }, 20, 0)).toEqual({ error: 'Write the time as 09:00.', part: undefined })
  })
})
