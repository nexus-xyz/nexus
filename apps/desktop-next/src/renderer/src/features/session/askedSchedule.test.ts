import { expect, test } from 'vitest'
import type { AskedAction, AskedSchedule } from '@shared/nexus-kit/protocol/types'
import { askedSchedule } from './askedSchedule'

const schedule: AskedSchedule = { id: 'sch_1', title: 'Tests', prompt: 'Run the tests', agent: 'claude', model: null, mode: 'auto', provider: 'subscription:claude:own', worktree: true, repo: null, when: { kind: 'weekly', days: [1, 2, 3, 4, 5], minute: 540 }, nextRunAt: '2026-12-21T12:00:00Z', nextRun: 'Mon 21 Dec 2026, 09:00 (America/Sao_Paulo, UTC-03:00)', maxRunsPerDay: 1, catchUp: true, webhook: false, overlap: 'skip', timeoutMinutes: null }
const around = { project: 'website', on: 'here' as const, zone: 'America/Sao_Paulo' }
const ask = (change: object = {}, more: object = {}, where: object = {}) => askedSchedule({ action: 'schedule.enable', question: 'Turn on the schedule “Tests”?', detail: 'D', schedule: { ...schedule, ...change }, ...more } as AskedAction & { schedule: AskedSchedule }, { ...around, ...where })
const line = (kind: string, asked: ReturnType<typeof ask>) => asked.lines.find((one) => one.kind === kind)

test('few lines say all that a yes allows', () => {
  expect(ask()).toEqual({
    lines: [
      { kind: 'when', text: 'Weekdays at 09:00', detail: 'First run: Mon 21 Dec 2026, 09:00. Runs only while Nexus is open on this computer.' },
      { kind: 'where', text: 'website', detail: 'A new worktree for each run' },
      { kind: 'agent', text: 'Claude Code, default model', detail: 'Permissions: Auto-approve. Billed to your Claude plan.' },
      { kind: 'limits', text: 'At most 1 run a day. A missed run starts late. If a run is still in progress, the next one is skipped. No time limit.' },
    ],
    rest: [],
    message: 'Run the tests',
  })
})

test('what makes it riskier is said: never asks, a webhook, the folder itself, runs side by side', () => {
  const asked = ask({ mode: 'bypassPermissions', webhook: true, worktree: false, overlap: 'allow', catchUp: false, timeoutMinutes: 30, maxRunsPerDay: 4 })
  expect(line('agent', asked)).toMatchObject({ warn: 'Permissions: Do everything: never asks.', detail: 'Billed to your Claude plan.' })
  expect(line('when', asked)?.detail).toContain('A webhook can start it too.')
  expect(line('where', asked)?.detail).toBe("In the project's folder")
  expect(line('limits', asked)?.text).toBe('At most 4 runs a day. A missed run is skipped. Runs can overlap. Stops after 30 minutes.')
})

test('nothing stays out of sight: unknown fields, unknown times, a title the question leaves out', () => {
  expect(ask({ sandbox: 'off' }, { extra: 1 }).rest).toEqual([['extra', 1], ['sandbox', 'off']])
  expect(line('when', ask({ when: { kind: 'weekly', days: [1], minute: 540, weeks: 2 } }))?.text).toBe('{"kind":"weekly","days":[1],"minute":540,"weeks":2}')
  expect(line('when', ask({ when: { kind: 'monthly' } }))?.text).toBe('{"kind":"monthly"}')
  expect(line('title', ask({}, { question: 'Turn it on?' }))?.text).toBe('Tests')
  expect(line('limits', ask({ overlap: 'replace' }))?.text).toContain('Overlap: replace.')
})

test("another time zone stays on the first run, and the place is the session's own", () => {
  expect(line('when', ask({}, {}, { zone: 'Europe/Paris', on: 'cloud' }))?.detail).toBe('First run: Mon 21 Dec 2026, 09:00 (America/Sao_Paulo, UTC-03:00). Runs only while this cloud machine is on.')
  expect(line('when', ask({ when: { kind: 'manual' }, nextRun: null, nextRunAt: null }))).toMatchObject({ text: 'Manually', detail: 'No time starts it. Runs only while Nexus is open on this computer.' })
  expect(line('where', ask({ repo: 'web' }, {}, { project: undefined }))).toEqual({ kind: 'where', text: 'A new worktree of web for each run' })
})
