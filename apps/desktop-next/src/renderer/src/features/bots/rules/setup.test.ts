import { describe, expect, it } from 'vitest'
import type { PreviewTrigger, Trigger } from '@shared/rest/bots'
import { linesOf, previewOf, previewWords, recentNewBots, setupRefusal, undoable } from './setup'

const trigger = (more: Partial<Trigger>): Trigger => ({ id: 'new0', kind: 'time', prompt: 'Go', enabled: true, allowedSenders: [], ...more })
const names = { every: [], channels: [{ id: 'C1', name: 'support' }], teams: [] }
const lines = (change: Partial<Parameters<typeof linesOf>[0]>, before: Trigger[] = []) => linesOf({ add: [], remove: [], ...change }, before, names, (id) => ({ p1: 'website' })[id] ?? id, 'America/Sao_Paulo')

describe('what the person says yes to', () => {
  it('puts a schedule in their own zone, and names another one', () => {
    const at = (timezone: string) => lines({ add: [trigger({ schedule: { cron: '0 9 * * 1-5', timezone } })] })[0]!.words
    expect(at('')).toBe(at('America/Sao_Paulo'))
    expect(at('Asia/Tokyo')).toBe(`${at('')} (Asia/Tokyo)`)
  })
  it('names the channel, the repositories and the projects', () => {
    const push = (repo: string) => trigger({ kind: 'github', filter: { kind: 'push', repo } })
    expect(lines({ projects: ['p1'], add: [trigger({ kind: 'slack', filter: { channel: 'C1' } }), push('acme/a'), push('acme/b')] }).map(({ words }) => words)).toEqual(['A message in #support', 'A push · acme/a, acme/b', 'Works in website'])
  })
  it('shows a filter that it has no words for as it is', () => {
    expect(lines({ add: [trigger({ kind: 'github', filter: { kind: 'push', secret: 'x' } })] })[0]!.words).toContain('"secret":"x"')
  })
  it('knows which proposed triggers each line stands for', () => {
    const push = (repo: string, i: number) => trigger({ id: `new${i}`, kind: 'github', filter: { kind: 'push', repo } })
    expect(lines({ add: [trigger({ schedule: { cron: '0 9 * * *', timezone: '' } }), push('acme/a', 1), push('acme/b', 2)] }).map(({ added }) => added)).toEqual([[0], [1, 2]])
  })
  it('says which trigger goes, also once it is gone', () => {
    expect(lines({ remove: ['t1'] }, [trigger({ id: 't1', kind: 'slack', filter: { channel: 'C1' } })])[0]).toMatchObject({ words: 'A message in #support', gone: true })
    expect(lines({ remove: ['t1'] })[0]).toMatchObject({ words: 'A trigger', gone: true })
  })
})

describe('when the proposed triggers would fire', () => {
  const now = Date.parse('2026-12-21T12:00:00Z')
  const time = (index: number, ...runs: string[]): PreviewTrigger => ({ index, kind: 'time', nextRuns: runs.map(Date.parse), events: [] })
  const event = (index: number, events: [string, string][], reason?: PreviewTrigger['reason']): PreviewTrigger => ({ index, kind: 'github', nextRuns: [], events: events.map(([at, summary]) => ({ at: Date.parse(at), summary })), reason })
  const words = (triggers: PreviewTrigger[], added: number[], zone = 'America/Sao_Paulo') => previewWords({ triggers }, added, zone, now)

  it('replaces an unzoned preview without changing explicit zones or the proposal', () => {
    const local = trigger({ schedule: { cron: '0 9 * * 1-5', timezone: '' } })
    const tokyo = trigger({ schedule: { cron: '0 8 * * *', timezone: 'Asia/Tokyo' } })
    const change = { add: [local, tokyo], remove: [], connect: [], more: false }
    const preview = { triggers: [time(0, '2026-12-22T09:00:00Z')] }
    const proposal = { change, preview, state: 'open' } as const
    const request = previewOf(proposal, 'America/Sao_Paulo')
    expect(request.preview).toBeUndefined()
    expect(request.change.add.map((one) => one.schedule?.timezone)).toEqual(['America/Sao_Paulo', 'Asia/Tokyo'])
    expect(local.schedule?.timezone).toBe('')
    expect(previewOf({ ...proposal, change: { ...change, add: [tokyo] } }, 'UTC').preview).toBe(preview)
    expect(previewOf({ ...proposal, state: 'applied' }, 'UTC').preview).toBe(preview)
  })
  it('shows the next runs in the person’s zone, the soonest first', () => {
    const runs = ['2026-12-23T12:00:00Z', '2026-12-21T12:30:00Z', '2026-12-22T12:00:00Z', '2026-12-24T12:00:00Z']
    expect(words([time(0, ...runs)], [0])?.next).toEqual(['Today 09:30', 'Tue, Dec 22, 09:00', 'Wed, Dec 23, 09:00'])
    expect(words([time(0, '2026-12-22T00:30:00Z')], [0], 'Asia/Tokyo')?.next).toEqual(['Tue, Dec 22, 09:30'])
  })
  it('shows the newest events of every trigger of a line, or why there are none', () => {
    const matches = words([event(1, [['2026-12-20T12:00:00Z', 'Older']]), event(2, [['2026-12-21T11:00:00Z', 'Newest']])], [1, 2], 'UTC')
    expect(matches).toEqual({ next: [], recent: [{ when: 'Today 11:00', summary: 'Newest' }, { when: 'Sun, Dec 20, 12:00', summary: 'Older' }], none: undefined })
    expect(words([event(0, [], 'no_recent_events')], [0])?.none).toBe('No matching events in the last 7 days')
    expect(words([event(0, [], 'events_not_kept')], [0])?.none).toBe("Can't show past events. The trigger still works.")
    expect(words([event(0, [], 'unknown')], [0])?.none).toBe('No recent events to show')
    expect(words([event(0, [])], [0])?.none).toBe('No recent events to show')
  })
  it('shows the first run and the runs a day of a schedule that runs more than once every day', () => {
    const hourly = ['2026-12-21T13:00:00Z', '2026-12-21T14:00:00Z', '2026-12-21T15:00:00Z']
    const perDay = (cron: string) => lines({ add: [trigger({ schedule: { cron, timezone: '' } })] })[0]!.perDay
    expect(previewWords({ triggers: [time(0, ...hourly)] }, [0], 'UTC', now, perDay('0 * * * *'))).toMatchObject({ next: ['Today 13:00'], perDay: 24 })
    // Three runs an hour apart, but only three a day: the count comes from the schedule, not the gaps.
    expect(perDay('0 9,10,11 * * *')).toBe(3)
    // Once a day, or only on some days: the dates say more than a count.
    expect(perDay('0 9 * * *')).toBeUndefined()
    expect(perDay('0 * * * 1-5')).toBeUndefined()
    expect(perDay('not a cron')).toBeUndefined()
  })
  it('says nothing of a line that the preview does not cover', () => {
    expect(words([time(0, '2026-12-22T12:00:00Z')], [1])).toBeUndefined()
    expect(words([time(0)], [0])).toBeUndefined()
    expect(previewWords(undefined, [0], 'UTC', now)).toBeUndefined()
  })
})

describe('the undo of a change in force', () => {
  it('lasts until its time ends, for an accepted or applied change', () => {
    expect(undoable({ state: 'applied', undoUntil: 10 }, 9)).toBe(true)
    expect(undoable({ state: 'accepted', undoUntil: 10 }, 9)).toBe(true)
    expect(undoable({ state: 'applied', undoUntil: 10 }, 10)).toBe(false)
    expect(undoable({ state: 'applied' }, 9)).toBe(false)
    for (const state of ['open', 'rejected', 'undone', 'replaced', 'unknown'] as const) expect(undoable({ state, undoUntil: 10 }, 9)).toBe(false)
  })
})

describe('why Gateway refused an answer', () => {
  it('says each known code in plain words, and leaves the rest to the generic notice', () => {
    expect(setupRefusal({ status: 409, code: 'bot_setup_changed' })).toBe('The setup changed since. Ask the bot again.')
    expect(setupRefusal({ status: 409, code: 'bot_setup_replaced' })).toBe('The bot proposed something newer.')
    expect(setupRefusal({ status: 409, code: 'bot_setup_decided' })).toBe('This proposal was already answered.')
    expect(setupRefusal({ status: 409, code: 'bot_setup_undo_expired' })).toBe('The time to undo this ended.')
    expect(setupRefusal({ status: 403, code: 'bots_person_only' })).toContain('Only a person')
    expect(setupRefusal({ status: 404, code: 'bot_setup_off' })).toBe('Setup by talking is off for this bot.')
    expect(setupRefusal({ status: 409, code: 'toString' })).toBeUndefined()
    expect(setupRefusal(new Error('x'))).toBeUndefined()
    expect(setupRefusal(null)).toBeUndefined()
  })
})

describe('the new bots on the Nexus page', () => {
  it('shows those that wait, and those decided in the last day', () => {
    const day = 86_400_000
    const all = [{ state: 'open' }, { state: 'accepted', settledAt: 10 * day }, { state: 'rejected', settledAt: 5 * day }, { state: 'replaced' }]
    expect(recentNewBots(all, 10.5 * day)).toEqual(all.slice(0, 2))
  })
})
