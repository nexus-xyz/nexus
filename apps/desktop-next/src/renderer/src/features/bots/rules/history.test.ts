import { describe, expect, it } from 'vitest'
import type { RunPage } from '@shared/rest/bots'
import { readRun } from '@shared/rest/bots/calls'
import { askOlder, canOlder, costOf, firstPage, isCapped, metaOf, outcomeOf, rangeOf, sessionLabel, shownOf, takeHead, takeOlder, tookOf, whenOf, wokeBy } from './history'

const run = (over: object = {}) => readRun({ id: 'r', status: 'done', queuedAt: '2026-12-18T09:00:00Z', ...over })!
/** Runs `from` down to `to`. */
const page = (from: number, to: number, next?: string | null): RunPage => ({ runs: Array.from({ length: from - to + 1 }, (_, n) => run({ id: `r${from - n}` })), next: next ?? undefined, cursor: next !== undefined })
const ends = (h: Parameters<typeof shownOf>[0]) => [shownOf(h)[0]!.id, shownOf(h).at(-1)!.id]

describe('pages', () => {
  it('go by Gateway’s cursor, and back through those that are held', () => {
    let h = firstPage(page(100, 81, 'r81'))
    expect(askOlder(h)).toEqual({ limit: 20, before: 'r81' })
    h = takeOlder(h, page(80, 61, 'r61'))
    expect([ends(h), rangeOf(h)]).toEqual([['r80', 'r61'], '21–40'])
    expect(askOlder({ ...h, page: 0 })).toBeUndefined()
    h = takeOlder(h, page(60, 55, null))
    expect([rangeOf(h), canOlder(h), isCapped(h)]).toEqual(['41–46', false, false])
  })
  it('of an older Gateway come from its newest hundred, and the last says so', () => {
    let h = firstPage(page(150, 131))
    expect(askOlder(h)).toEqual({ limit: 100 })
    h = takeOlder(h, page(150, 51))
    expect(ends(h)).toEqual(['r130', 'r111'])
    expect(isCapped(h)).toBe(false)
    h = { ...h, page: 4 }
    expect([askOlder({ ...h, page: 3 }), canOlder(h), isCapped(h)]).toEqual([undefined, false, true])
    expect(canOlder(firstPage(page(5, 1)))).toBe(false)
  })
  it('take new runs on top, and start over when there are more than a page', () => {
    const h = firstPage(page(100, 81, 'r81'))
    const fresh = takeHead(h, page(102, 83, 'r83'))
    expect([fresh.runs.length, ends(fresh), askOlder(fresh)?.before]).toEqual([22, ['r102', 'r83'], 'r81'])
    expect(ends(takeHead(h, page(140, 121, 'r121')))).toEqual(['r140', 'r121'])
  })
})

describe('a row', () => {
  it('says what woke it', () => {
    expect(wokeBy(run({ source: 'time', triggerId: 't' }), 'Weekdays at 09:00').full).toBe('Schedule · Weekdays at 09:00')
    expect(wokeBy(run({ source: 'github', triggerId: 't', message: 'CI failed' }), 'A push').short).toBe('CI failed')
    // A chat message starts its run as Run now does.
    expect(wokeBy(run({ source: 'manual', message: 'hello' }))).toMatchObject({ icon: 'chat', short: '“hello”' })
    expect(wokeBy(run({ source: 'manual' })).short).toBe('Run now')
    expect(wokeBy(run({ triggerId: 't' })).short).toBe('A trigger')
    expect(wokeBy(run({ source: 'bot', message: 'hi' })).full).toBe('Message from another bot · “hi”')
  })
  it('says what came of it, or why nothing did', () => {
    expect(outcomeOf(run({ outcomeLine: 'Fixed 2 tests' }))).toEqual({ text: 'Fixed 2 tests', tone: 'plain', why: false })
    expect(outcomeOf(run({ status: 'queued', reason: { code: 'no_plan' } }))).toMatchObject({ text: 'Waiting for your plan', why: true })
    expect(outcomeOf(run({ status: 'expired', attempt: 2 }))).toMatchObject({ text: "It didn't start. It tried 2 times.", tone: 'faint' })
    expect(outcomeOf(run({ status: 'failed', reason: { code: 'budget_limit' }, outcomeLine: 'x' }))).toMatchObject({ text: "You've reached your monthly limit", tone: 'error' })
    expect(outcomeOf(run({ status: 'needs_decision' }))).toMatchObject({ text: 'Needs your input', tone: 'strong' })
  })
  it('says when, how long and how much', () => {
    const now = new Date(2026, 11, 18, 12).getTime()
    expect(whenOf(new Date(2026, 11, 18, 9, 5).getTime(), now)).toBe('Today, 9:05 AM')
    expect(whenOf(new Date(2026, 11, 17, 23, 59).getTime(), now)).toBe('Yesterday, 11:59 PM')
    expect(whenOf(new Date(2026, 11, 15, 17, 12).getTime(), now)).toBe('Tue 15 Dec, 5:12 PM')
    expect(whenOf(new Date(2025, 11, 15, 17, 12).getTime(), now)).toBe('Mon 15 Dec 2025, 5:12 PM')
    const took = (seconds: number) => tookOf(run({ startedAt: '2026-12-18T09:00:00Z', endedAt: new Date(Date.parse('2026-12-18T09:00:00Z') + seconds * 1000).toISOString() }), 0)
    expect([40, 185, 3600, 3900].map(took)).toEqual(['40 s', '3 min', '1 h', '1 h 5 min'])
    expect(tookOf(run(), 0)).toBe('—')
    expect([0, 2_814, 9_000, 10_000, 90_000].map(costOf)).toEqual(['—', '$0.002814', '$0.009000', '$0.01', '$0.09'])
    expect(metaOf(run({ attempt: 0, spendMicros: 90_000 }))).toMatch(/^Queued \d{1,2}:\d\d:\d\d [AP]M · Attempt 1 · \$0\.09$/)
  })
  it('names each of its sessions', () => {
    const { sessions } = run({ sessions: [{ id: 'a', role: 'run' }, { id: 'b', role: 'run', attempt: 2 }, { id: 'c', role: 'worker' }, { id: 'd', role: 'later' }] })
    expect(sessions.map((_, at) => sessionLabel(sessions, at))).toEqual(['Run', 'Run · attempt 2', 'A session it started 1', 'A session it started 2'])
    expect(sessionLabel(sessions.slice(0, 3), 2)).toBe('A session it started')
    const titled = sessions.map((one) => (one.id === 'c' ? { ...one, title: 'Test it' } : one))
    expect(sessionLabel(titled, 2)).toBe('Test it')
    expect(sessionLabel(titled, 3)).toBe('A session it started')
  })
})
