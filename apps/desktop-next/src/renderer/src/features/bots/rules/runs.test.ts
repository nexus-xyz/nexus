import { describe, expect, it } from 'vitest'
import { readBot, readRun } from '@shared/rest/bots/calls'
import { badMessage, closedLine, holdLine, type Note, refuses, sentOf, sessionOf, stand } from './runs'

const QUEUED = '2026-12-15T10:00:00Z'
const after = (minutes: number) => Date.parse(QUEUED) + minutes * 60_000
const run = (over: object = {}) => readRun({ id: 'r1', status: 'queued', queuedAt: QUEUED, message: 'hi', ...over })!
const bot = (over: object = {}) => readBot({ id: 'b', ...over })!
const alone = (one: ReturnType<typeof run>, minutes: number, of = bot()) => stand(of, one, [one], false, after(minutes))
const note = (one: ReturnType<typeof run>, minutes = 999): Note => {
  const { line } = alone(one, minutes)
  if (line.kind !== 'note') throw new Error(`no note: ${line.kind}`)
  return line
}

describe('where a message stands', () => {
  it('starts in the chat, and says so when the start is late', () => {
    for (const minutes of [0, 1, -5]) expect(alone(run(), minutes)).toEqual({ place: 'chat', line: { kind: 'starting' } })
    expect(alone(run({ queuedAt: 'soon' }), 60).line.kind).toBe('starting')
    expect(note(run(), 4)).toMatchObject({ title: 'Not started yet · 4 min', act: 'take-back' })
  })
  it('waits over the box behind another, and its start counts from the end of that one', () => {
    const [third, second] = [run({ id: 'r3' }), run({ id: 'r2' })]
    const place = (one: typeof third, runs: (typeof third)[]) => stand(bot(), one, runs, false, after(60))
    const busy = [third, second, run({ status: 'running' })]
    expect([place(third, busy).place, place(second, busy).place]).toEqual(['queue', 'queue'])
    const free = [third, second, run({ status: 'done', endedAt: '2026-12-15T10:59:00Z' })]
    expect(place(third, free).place).toBe('queue')
    expect(place(second, free)).toEqual({ place: 'chat', line: { kind: 'starting' } })
  })
  it('is held by a pause, but not by the hour’s quota', () => {
    for (const [pausedReason, resume] of [['owner', true], ['admin', true], ['kill_switch', false], [undefined, false]] as const) {
      const of = bot({ paused: true, pausedReason })
      expect(alone(run(), 60, of).place).toBe('queue')
      expect(holdLine(of)!.includes('resume')).toBe(resume)
      expect(refuses(of)!.includes('Resume')).toBe(resume)
    }
    const quota = bot({ paused: true, pausedReason: 'quota' })
    expect(alone(run(), 0, quota).line.kind).toBe('starting')
    expect([holdLine(quota), refuses(quota)]).toEqual([undefined, undefined])
  })
  it('is gone once taken back, and a run that began and was cancelled is not', () => {
    expect(alone(run({ status: 'cancelled' }), 2).place).toBe('gone')
    expect(alone(run({ status: 'cancelled', startedAt: QUEUED }), 2).place).toBe('chat')
  })
})

describe('the line under a run', () => {
  it('says that it ended without an answer, and offers to send a person’s message again', () => {
    const failed = { status: 'failed', startedAt: '2026-12-15T10:00:10Z', endedAt: '2026-12-15T10:01:30Z' }
    expect(note(run(failed))).toEqual({ kind: 'note', trouble: true, title: 'It stopped before it could answer', detail: 'After 1 min 20 s.', act: 'send-again' })
    const told = run({ ...failed, outcomeLine: 'The repository is gone.' })
    expect(note(told).detail).toBe('The repository is gone.')
    expect(stand(bot(), told, [told], true, after(9)).line).toMatchObject({ detail: 'After 1 min 20 s.' })
    expect(note(run({ status: 'failed', message: null })).act).toBeUndefined()
  })
  it('tells a run that did not start from one that stopped', () => {
    expect(note(run({ status: 'expired' }))).toMatchObject({ title: "It didn't start", detail: 'It waited more than 6 hours.' })
    expect(note(run({ status: 'expired', attempt: 3 })).detail).toBe('It tried 3 times.')
    expect(note(run({ status: 'failed', startedAt: '2026-12-15T16:00:01Z' })).title).toBe("It didn't start")
    expect(note(run({ status: 'failed', startedAt: '2026-12-15T16:00:00Z' })).title).toBe('It stopped before it could answer')
    const failed = (errorCode?: string) => note(run({ status: 'expired', attempt: 1, reason: { code: 'start_failed', errorCode } })).detail
    expect(failed('cloud_capacity')).toBe('No cloud machine was free. It tried once.')
    expect(failed('toString')).toBe("The cloud machine didn't start. It tried once.")
    expect(note(run({ status: 'failed', reason: { code: 'cloud_unavailable' } })).title).toBe("It couldn't start")
  })
  it('asks for the ChatGPT cloud login when a Codex run lacks a plan', () => {
    const waiting = alone(run({ reason: { code: 'plan_unsupported' } }), 0, bot({ agent: 'codex' }))
    expect(waiting.line).toMatchObject({ title: 'Check your ChatGPT plan', act: 'switch-account' })
    const { line } = alone(run({ reason: { code: 'no_plan' } }), 0, bot({ agent: 'codex' }))
    expect(line).toMatchObject({ title: 'Waiting for your ChatGPT plan', act: 'connect' })
  })
  it('says what a run on the person’s plan waits for', () => {
    expect(note(run({ reason: { code: 'plan_used_up', untilMs: after(90) } }), 0)).toMatchObject({ title: expect.stringMatching(/used up until \d{1,2}:\d\d [AP]M$/), act: 'switch-account' })
    expect(note(run({ reason: { code: 'no_plan' } }), 0).act).toBe('connect')
    expect(note(run({ reason: { code: 'plan_unsupported' } }), 30)).toMatchObject({ title: 'No plan can run this agent in the cloud', act: 'switch-account' })
    expect(note(run({ reason: { code: 'waiting_for_computer' } }), 30)).toEqual({ kind: 'note', trouble: false, title: 'Waiting for your computer' })
    expect(alone(run({ reason: { code: 'later' } }), 0).line.kind).toBe('starting')
  })
  it('shows only the person’s own limit', () => {
    const limit = (level: string, limitMicros: number) => note(run({ status: 'failed', reason: { code: 'budget_limit', level, limitMicros } })).detail
    expect(limit('person', 1_500_000)).toBe('Your limit is $1.50 a month.')
    expect(limit('team', 9_000_000)).toBe('A Nexus budget blocked this run.')
  })
})

it('takes a message of 1 to 4,000 characters', () => {
  expect(badMessage('  ')).toBe('Write a message first.')
  expect(badMessage('é'.repeat(4000))).toBeUndefined()
  expect(badMessage('a'.repeat(4001))).toMatch(/too long/)
})
it('walks each sent text once, in its newest place', () => {
  expect(sentOf([run({ message: 'a' }), run({ message: 'b' }), run({ message: ' a ' }), run({ message: null })])).toEqual(['b', 'a'])
})
it('reads the session of the newest attempt, never a worker’s', () => {
  expect(sessionOf(run({ sessions: [{ id: 'a', role: 'run', attempt: 1 }, { id: 'b', role: 'run', attempt: 2 }, { id: 'w', role: 'worker', attempt: 9 }] }))).toBe('b')
  expect(sessionOf(run())).toBeUndefined()
})
it('says why steps are not here', () => {
  expect(closedLine('refused', 'Acme', false)).toBe("Acme's bot did this run. Only its owner sees the steps.")
  expect(closedLine('refused', undefined, true)).toBe("You can't open this run's steps. Its answer shows here when it ends.")
  expect(closedLine('history_off', undefined, false)).toContain('were not saved')
})
