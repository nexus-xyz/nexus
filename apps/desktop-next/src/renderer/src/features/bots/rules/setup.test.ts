import { describe, expect, it } from 'vitest'
import type { Trigger } from '@shared/rest/bots'
import { linesOf } from './setup'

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
  it('says which trigger goes, also once it is gone', () => {
    expect(lines({ remove: ['t1'] }, [trigger({ id: 't1', kind: 'slack', filter: { channel: 'C1' } })])[0]).toMatchObject({ words: 'A message in #support', gone: true })
    expect(lines({ remove: ['t1'] })[0]).toMatchObject({ words: 'A trigger', gone: true })
  })
})
