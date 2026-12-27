import { describe, expect, it } from 'vitest'
import { readRun } from '@shared/rest/bots/calls'
import { canStartFresh, eventTitle, eventWords, firstLine, isQuiet, itemsOf, kindWords, partOf, placeOf, queueOf, workersOf } from './turns'

const run = (id: string, turn: object, over: object = {}) => readRun({ id, status: 'done', queuedAt: '2026-12-21T10:00:00Z', turn: { kind: 'event', generation: 4, state: 'done', ...turn }, ...over })!
const event = (title: string, source = 'github', kind = 'check_suite.requested') => ({ runId: 'x', event: { source, kind, title, payload: null } })
const quiet = (id: string, source = 'github', over: object = {}) => run(id, { quiet: true, members: [event('CI', source)], ...over })

describe('what Gateway sends of a turn', () => {
  it('is read from its samples', () => {
    const { turn } = run('brun_7', { sessionId: 'cs_conv_4', state: 'accepted', startEvent: 41, members: [{ runId: 'brun_7', event: { source: 'github', kind: 'pull_request.opened', title: 'PR #2241 opened', payload: { number: 2241, nested: {} } } }, { runId: 'brun_8', event: { source: 'github', title: 'PR #2241 synchronized', payload: null } }], posted: [{ source: 'slack', target: '#acme-bots' }] })
    expect(turn).toMatchObject({ kind: 'event', state: 'accepted', session: 'cs_conv_4', start: 41, end: undefined, merged: 2, title: 'PR #2241 synchronized', posted: ['#acme-bots'], quiet: false })
    expect(eventTitle(turn!)).toBe('2 events · PR #2241 synchronized')
    expect(kindWords('pull_request.opened')).toBe('Pull request opened')
  })
  it('is no turn when the conversation could not take it', () => {
    expect(run('r', { state: 'per_run', legacyReason: 'image' })).toMatchObject({ turn: undefined, alone: 'image' })
    expect(run('r', { state: 'per_run', legacyReason: 'new' }).alone).toBe('unknown')
  })
})

it('keeps each turn to its own part of the session', () => {
  const events = [1, 2, 3, 4, 5].map((seq) => ({ seq, at: 0, body: null }))
  const seqs = (turn: object, next?: number) => partOf(events, run('r', turn).turn!, next).map(({ seq }) => seq)
  expect(seqs({ startEvent: 2, endEvent: 3 })).toEqual([2, 3])
  expect(seqs({ startEvent: 2 }, 4)).toEqual([2, 3])
  expect(seqs({ startEvent: 4 })).toEqual([4, 5])
  expect(seqs({})).toEqual([])
})
it('never takes the session of another generation', () => {
  const talk = { session: 'now', generation: 5, needsSignIn: false }
  expect(placeOf(run('r', {}), talk)).toBeUndefined()
  expect(placeOf(run('r', { generation: 5 }), talk)).toBe('now')
  expect(placeOf(run('r', { sessionId: 'old' }), talk)).toBe('old')
})

it('folds quiet events of one trigger in a row, and nothing else', () => {
  const names = (...runs: ReturnType<typeof run>[]) => itemsOf(runs).map((item) => (item.kind === 'fold' ? item.title : item.run.id))
  expect(names(quiet('a'), quiet('b'), run('c', {}), quiet('d'))).toEqual(['2 quiet events', 'c', 'd'])
  expect(names(quiet('a', 'time'), quiet('b', 'time'), quiet('c'))).toEqual(['2 quiet checks', 'c'])
  expect(names(quiet('a'), quiet('b', 'github', { skipped: true }))).toEqual(['a', 'b'])
  // The bot always answers a person.
  expect(isQuiet(quiet('a', 'chat', { kind: 'message' }).turn!)).toBe(false)
})
it('says each word of an event once', () => {
  const words = (source: string, kind: string | null, title: string, message?: string, more: object = {}) => {
    const { name, kind: what, title: said } = eventWords(run('r', { members: [{ runId: 'x', event: { source, kind, title, payload: null } }], ...more }).turn!, message)
    return [name, what, said].filter(Boolean).join(' | ')
  }
  expect(words('time', 'schedule', 'Look at the open pull requests')).toBe('Schedule | Look at the open pull requests')
  // Gateway titles an event that says nothing by its source.
  expect(words('time', null, 'time')).toBe('Schedule')
  expect(words('time', null, 'time', 'Look at the open pull requests')).toBe('Schedule | Look at the open pull requests')
  expect(words('webhook', null, 'webhook')).toBe('Webhook')
  expect(words('webhook', 'webhook', 'webhook')).toBe('Webhook')
  expect(words('webhook', 'deploy.done', 'webhook')).toBe('Webhook | Deploy done')
  expect(words('github', 'check_suite.completed', 'CI failed on #412')).toBe('GitHub | Check suite completed | CI failed on #412')
  expect(words('github', 'push', 'github')).toBe('GitHub | Push')
  expect(words('slack', 'mention', 'Mention')).toBe('Slack | Mention')
  expect(words('linear', null, 'Linear')).toBe('Linear')
  expect(words('bot', 'message', 'Is it green?')).toBe('Another bot | Message | Is it green?')
  expect(words('worker', null, 'worker')).toBe('A session it started')
  expect(words('sentry', null, 'sentry')).toBe('Event')
  const two = { source: 'webhook', kind: 'deploy.done', title: 'webhook', payload: null }
  expect(words('webhook', null, '', undefined, { members: [{ runId: 'x', event: two }, { runId: 'y', event: two }] })).toBe('Webhook | 2 events · Deploy done')
})
it('takes the person first, then the events of each trigger as one row', () => {
  const rows = queueOf([quiet('e1', 'github', { group: 'g' }), quiet('t', 'time', { group: 'h' }), quiet('e2', 'github', { group: 'g' }), run('m', { kind: 'message' })])
  expect(rows.map((row) => (row.kind === 'run' ? row.run.id : `${row.run.id} ${row.title}`))).toEqual(['m', 'e1 2 events · CI', 't CI'])
})

it('shows a session that the bot started where it started it, and done once its end came', () => {
  const from = run('a', {}, { sessions: [{ id: 'talk', role: 'run' }, { id: 'w', role: 'worker' }] })
  const end = run('b', { kind: 'worker_end', worker: { sessionId: 'w', originRun: 'a', title: 'Fix CI' } })
  expect(workersOf(from, [from])).toEqual([{ session: 'w', title: undefined, done: false }])
  expect(workersOf(from, [end, from])).toEqual([{ session: 'w', title: 'Fix CI', done: true }])
  expect(workersOf(end, [end, from])).toEqual([])
  expect(workersOf(end, [end])).toEqual([{ session: 'w', title: 'Fix CI', done: true }])
})
it('reads the first line that the bot said itself', () => {
  const said = (text: string, parent: string | null = null) => ({ seq: 1, at: 0, body: { kind: 'text', text, parent } })
  expect(firstLine([said('Inner', 't1'), said('OUTCOME: ok\n\n It is green.\nMore')])).toBe('It is green.')
})
it('starts fresh only when nothing is under way', () => {
  const talk = { session: 's', generation: 4, needsSignIn: false }
  expect(canStartFresh([run('a', {})], talk)).toBe(true)
  expect(canStartFresh([run('a', { state: 'accepted' })], talk)).toBe(false)
  expect(canStartFresh([], { ...talk, session: undefined })).toBe(false)
  expect(canStartFresh([], undefined)).toBe(false)
})
