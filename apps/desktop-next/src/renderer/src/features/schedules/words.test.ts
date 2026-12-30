import type { Schedule, ScheduleRun } from '@shared/nexus-kit/protocol/types'
import { expect, test } from 'vitest'
import { changed } from '@/models/schedules'
import { draftOf, emptyDraft, requestOf } from './draft'
import { byProject, can, clockOf, curlOf, runOf, stateOf, timesOf, whenOf } from './words'

const schedule: Schedule = {
  id: 'sch_1', project: 'pr_a', projectName: 'website', title: 'Triage', agent: 'claude', mode: 'default', provider: 'nexus', worktree: true,
  when: { kind: 'weekly', days: [4, 1], minute: 510 }, enabled: true, runsPerDay: 12, catchUp: true, overlap: 'skip', runs: [], createdAt: '2026-12-20T09:00:00Z',
}
const run = (more: Partial<ScheduleRun>): ScheduleRun => ({ at: '2026-12-20T09:00:00Z', trigger: 'time', status: 'started', ...more })

test('times read as the team’s page says them', () => {
  const every = (minutes: number) => timesOf({ kind: 'interval', minutes })
  expect([every(45), every(60), every(180), every(1440), every(2880)]).toEqual(['Every 45 minutes', 'Every hour', 'Every 3 hours', 'Every day', 'Every 2 days'])
  const on = (days: number[]) => timesOf({ kind: 'weekly', days, minute: 510 })
  expect([on([1, 2, 3, 4, 5]), on([6, 0]), on([4, 1]), on([0, 1, 2, 3, 4, 5, 6])]).toEqual(['Weekdays at 08:30', 'Weekends at 08:30', 'Mon, Thu at 08:30', 'Every day at 08:30'])
  expect(timesOf({ kind: 'manual' })).toBe('Manually')
  expect(timesOf(undefined)).toBe("Can't show these times")
  expect(clockOf(0)).toBe('00:00')
  expect(whenOf(new Date(2026, 11, 25, 9, 5).toISOString())).toBe('Fri, Dec 25, 09:05')
})

test('a schedule says how it stands, and offers only what works', () => {
  expect(stateOf({ ...schedule, enabled: false }).text).toBe('Off')
  expect(stateOf({ ...schedule, enabled: false, waitsForPerson: true })).toEqual({ text: 'Off, needs your approval', tone: 'waiting' })
  expect(stateOf(schedule).text).toBe('On, runs only when you start it')
  expect(can(schedule)).toEqual({ change: true, toggle: true, remove: true })
  expect(can({ ...schedule, newer: true })).toEqual({ change: false, toggle: true, remove: true })
  expect(can({ ...schedule, newer: true, enabled: false }).toggle).toBe(false)
  expect(can({ ...schedule, enabled: false, movedToBot: 'bot_1' })).toEqual({ change: false, toggle: false, remove: false })
})

test('a run says what it did', () => {
  expect(runOf(run({ trigger: 'now' }))).toBe('Started with Run now')
  expect(runOf(run({ status: 'skipped', note: 'Skipped: the last run is still running.' }))).toBe('Skipped: the last run is still running.')
  expect(runOf(run({ status: 'failed', trigger: 'webhook', note: 'no key' }))).toBe('Failed from the webhook: no key')
  expect(runOf(run({ status: 'failed' }))).toBe('Failed: the session did not start')
})

test('closed projects come last', () => {
  expect(byProject([{ ...schedule, projectName: undefined }, schedule, { ...schedule, projectName: 'api' }]).map(({ name }) => name)).toEqual(['api', 'website', 'Closed projects'])
})

test('a push changes the list it is about', () => {
  const [a, b] = [schedule, { ...schedule, id: 'sch_2' }]
  expect(changed([a], { schedules: [b] })).toEqual([a, b])
  expect(changed([a, b], { schedules: [{ ...a, enabled: false }], removed: ['sch_2'] })).toEqual([{ ...a, enabled: false }])
  expect(changed([a, b], { reset: true, schedules: [b] })).toEqual([b])
  expect(changed([a], { reset: true })).toEqual([])
})

test('a saved schedule comes back from its form as it was', () => {
  const asked = requestOf(draftOf({ ...schedule, model: 'claude-opus-5-6', timeoutMinutes: 30 }, 'Look.'))
  expect(asked).toMatchObject({ prompt: 'Look.', when: { kind: 'weekly', days: [1, 4], minute: 510 }, model: 'claude-opus-5-6', effort: 'default', mode: 'default', runsPerDay: 12, timeoutMinutes: 30 })
  expect(requestOf(draftOf({ ...schedule, when: { kind: 'interval', minutes: 90 } }, 'Look.'))).toMatchObject({ when: { kind: 'interval', minutes: 90 } })
})

test('the form says what to fix', () => {
  const draft = { ...emptyDraft('pr_a'), prompt: 'Look.' }
  expect(requestOf(draft)).toHaveProperty('when')
  expect(requestOf({ ...draft, project: '' })).toMatchObject({ field: 'project' })
  expect(requestOf({ ...draft, prompt: ' ' })).toMatchObject({ field: 'prompt', message: expect.stringMatching(/message/) })
  expect(requestOf({ ...draft, days: [] })).toMatchObject({ field: 'days', message: expect.stringMatching(/at least one day/) })
  expect(requestOf({ ...draft, at: '25:00' })).toMatchObject({ field: 'at', message: expect.stringMatching(/09:00/) })
  expect(requestOf({ ...draft, kind: 'interval', every: '5', unit: 'minutes' })).toMatchObject({ field: 'every', message: expect.stringMatching(/10 minutes/) })
  expect(requestOf({ ...draft, runsPerDay: '49' })).toMatchObject({ field: 'runsPerDay', message: expect.stringMatching(/1 to 48/) })
  expect(requestOf({ ...draft, timeout: '2000' })).toMatchObject({ field: 'timeout', message: expect.stringMatching(/1440/) })
})

test('a token cannot end its quotes in the copied command', () => {
  expect(curlOf('http://127.0.0.1:1/x', "a'b")).toBe(`curl -X POST 'http://127.0.0.1:1/x' -H 'Authorization: Bearer a'\\''b'`)
})
