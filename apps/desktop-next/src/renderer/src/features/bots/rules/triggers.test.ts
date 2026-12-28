import { describe, expect, it } from 'vitest'
import { readTrigger } from '@shared/rest/bots/calls'
import { newSchedule } from './schedule'
import { draftError, draftOf, draftTitle, emptyDraft, githubFilter, groupsOf, isSlackId, KNOWS_NOTHING, linearFilter, neverLine, nextOf, requestsOf, titleOf, type TriggerDraft, upgradeOf, writesOf, zoneOf } from './triggers'

const saved = (id: string, kind: string, over: object = {}) => readTrigger({ id, kind, prompt: 'Look', enabled: true, ...over })!
const push = (id: string, repo: string, over: object = {}) => saved(id, 'github', { filter: githubFilter('push', 'main', repo), ...over })
const known = { every: ['acme/web', 'acme/api'], channels: [{ id: 'C1', name: 'eng' }], teams: [{ id: 'team_1', name: 'Engineering' }] }

describe('what is saved', () => {
  it('names an event’s branch where it has one', () => {
    expect(githubFilter('check', ' main ', 'acme/web')).toEqual({ kind: 'ci_failed', branch: 'main', repo: 'acme/web' })
    expect(githubFilter('push', 'main')).toEqual({ kind: 'push', ref: 'refs/heads/main' })
    expect(githubFilter('comment', 'main', ' ')).toEqual({ kind: 'comment' })
    expect(linearFilter('comment', 'team_1')).toEqual({ kind: 'comment', action: 'create' })
    expect(linearFilter('changed', ' team_1 ')).toEqual({ kind: 'issue', action: 'update', teamId: 'team_1' })
  })
  it('is one trigger for each repository: those picked, else every one, else any', () => {
    const draft: TriggerDraft = { kind: 'github', event: 'push', branch: '', repos: ['a/b'], prompt: ' Check ' }
    const repos = (one: TriggerDraft, every: string[]) => requestsOf(one, every).map(({ filter }) => filter?.repo)
    expect(repos(draft, ['x/y'])).toEqual(['a/b'])
    expect(repos({ ...draft, repos: [] }, ['x/y', 'x/z'])).toEqual(['x/y', 'x/z'])
    expect(requestsOf({ ...draft, repos: [] }, [])).toEqual([{ kind: 'github', prompt: 'Check', filter: { kind: 'push' } }])
  })
  it('says what to fix first', () => {
    for (const kind of ['schedule', 'github', 'slack', 'linear'] as const) expect(draftError(emptyDraft(kind))).toBe('Write instructions for this trigger.')
    expect(draftError({ ...emptyDraft('slack'), prompt: 'x' })).toBe('Pick the channel.')
    expect(draftError({ kind: 'schedule', prompt: 'x', schedule: { ...newSchedule('UTC'), at: '25:00' } })).toBe('Fix the schedule first.')
    expect(draftError({ ...emptyDraft('github'), prompt: 'x' })).toBeUndefined()
  })
  it('knows a Slack id from a name', () => {
    expect(['C024BE91L', 'G0PRIVATE1'].every(isSlackId)).toBe(true)
    expect(['eng-alerts', 'c024be91l', 'C', 'D024BE91L', '#C024', ''].some(isSlackId)).toBe(false)
  })
})

describe('a row', () => {
  it('is all the GitHub triggers that differ only in their repository', () => {
    const all = [push('a', 'acme/web'), saved('t', 'time'), push('b', 'acme/api'), push('c', 'acme/web', { prompt: 'Other' }), push('d', 'acme/docs', { enabled: false }), saved('e', 'github', { filter: githubFilter('push', 'main') })]
    expect(groupsOf(all).map((group) => group.map(({ id }) => id))).toEqual([['a', 'b'], ['t'], ['c'], ['d'], ['e']])
  })
  it('opens in the form it was saved from, and stays closed in another shape', () => {
    const both = [push('a', 'acme/web'), push('b', 'acme/api')]
    expect(draftOf(both, KNOWS_NOTHING)).toEqual({ kind: 'github', event: 'push', branch: 'main', repos: ['acme/web', 'acme/api'], prompt: 'Look' })
    expect(draftOf(both, known)).toMatchObject({ repos: [] })
    expect(draftOf([saved('s', 'slack', { filter: { channel: 'C1', kind: 'mention' } })], known)).toEqual({ kind: 'slack', channel: 'C1', name: 'eng', mentions: true, prompt: 'Look' })
    expect(draftOf([saved('s', 'slack', { filter: { channel: 'eng-alerts' } })], known)).toMatchObject({ channel: '', name: '' })
    expect(draftOf([saved('l', 'linear', { filter: { kind: 'issue', action: 'update', teamId: 'team_1' } })], known)).toEqual({ kind: 'linear', event: 'changed', team: 'team_1', name: 'Engineering', prompt: 'Look' })
    const odd = [saved('1', 'github', { filter: { kind: 'deploy' } }), saved('2', 'slack', { filter: { channel: 'C1', user: 'U1' } }), saved('3', 'linear', { filter: { kind: 'issue', action: 'remove' } }), saved('4', 'time'), saved('5', 'webhook'), saved('6', 'mention')]
    for (const one of odd) expect(draftOf([one], known)).toBeUndefined()
  })
  it('says what wakes the bot', () => {
    expect(titleOf(push('a', 'acme/web'), known)).toBe('A push on main')
    expect(titleOf(saved('s', 'slack', { filter: { channel: 'C1', kind: 'mention' } }), known)).toBe('An @-mention in #eng')
    expect(titleOf(saved('l', 'linear', { filter: { kind: 'issue', action: 'create' } }), known)).toBe('A new issue in any team')
    expect(titleOf(saved('t', 'time', { schedule: { cron: '0 9 * * 1-5', timezone: 'UTC' } }), known)).toBe('Weekdays at 09:00')
    expect(titleOf(saved('x', 'telepathy'), known)).toBe('A trigger')
    expect(draftTitle({ kind: 'github', event: 'review', branch: 'main', repos: [], prompt: '' })).toBe('A review')
  })
  it('says when it can never run', () => {
    for (const kind of ['webhook', 'manual', 'mention']) expect(neverLine(saved('t', kind))).toMatch(/^This trigger never runs\./)
    expect(neverLine(saved('t', 'slack', { filter: { channel: 'eng-alerts' } }))).toContain('pick the channel again')
    expect(neverLine(saved('t', 'github', { filter: { event: 'pull_request' } }))).toContain('PR opens')
    expect(neverLine(push('a', 'acme/web'))).toBeUndefined()
    expect(neverLine(saved('t', 'time'))).toBeUndefined()
  })
  it('says the next run: Gateway’s time, else its own line’s', () => {
    const now = Date.parse('2026-12-15T10:42:00Z')
    const time = (over: object = {}) => saved('t', 'time', { schedule: { cron: '0 9 * * *', timezone: 'Asia/Tokyo' }, ...over })
    expect(nextOf(time({ nextRunAt: '2026-12-16T00:00:00Z' }), now, 'UTC')).toBe('Next: Wed, Dec 16, 00:00')
    expect(nextOf(time(), now, 'UTC')).toBe('Next: Wed, Dec 16, 09:00 Asia/Tokyo')
    expect(nextOf(time({ enabled: false }), now, 'UTC')).toBe('')
    expect(zoneOf(time(), 'UTC')).toBe('Asia/Tokyo')
    expect(zoneOf(time(), 'Asia/Tokyo')).toBe('')
    expect(nextOf(push('a', 'acme/web'), now, 'UTC')).toBe('')
  })
})

describe('saving a row again', () => {
  it('replaces, adds and deletes by repository, and keeps what the form does not show', () => {
    const row = [push('a', 'acme/web', { notify: 'on_change', enabled: false, allowedSenders: ['u_kim'] }), push('b', 'acme/api')]
    const writes = writesOf(row, requestsOf({ kind: 'github', event: 'check', branch: 'dev', repos: ['acme/api', 'acme/docs'], prompt: 'Fix it' }, []))
    expect(writes.map(({ kind }) => kind)).toEqual(['put', 'post', 'delete'])
    expect(writes[0]).toMatchObject({ id: 'b', trigger: { prompt: 'Fix it', enabled: true, filter: { repo: 'acme/api', branch: 'dev' } } })
    expect(writes[1]).toMatchObject({ trigger: { notify: 'on_change', enabled: false, allowedSenders: ['u_kim'], filter: { repo: 'acme/docs' } } })
    expect(writes[2]).toEqual({ kind: 'delete', id: 'a' })
  })
  it('rewrites an older app’s GitHub trigger once for each repository', () => {
    const old = saved('o', 'github', { filter: { event: 'check_run', action: 'failure', branch: 'main', repositories: ['acme/web', ' ', 'acme/api'] } })
    expect(upgradeOf(old)).toEqual({ rewrite: ['acme/web', 'acme/api'].map((repo) => expect.objectContaining({ prompt: 'Look', enabled: true, filter: { kind: 'ci_failed', branch: 'main', repo } })) })
    expect(upgradeOf(push('a', 'acme/web'))).toBeUndefined()
    expect(upgradeOf(saved('x', 'github', { filter: { event: 'deployment' } }))).toBeUndefined()
  })
})
