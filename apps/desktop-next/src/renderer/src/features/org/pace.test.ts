import { describe, expect, it } from 'vitest'
import type { TeamBudget } from '@shared/rest/teams'
import { byNeed, paceOf, paceWords } from './pace'

const budget = (spentUsd: number, more: Partial<TeamBudget> = {}): TeamBudget => ({ limitUsd: 100, spentUsd, reservedUsd: 0, period: 'month', resetsAt: '2027-01-01T00:00:00Z', ...more })
/** Ten of December's 31 days are over. */
const now = Date.parse('2026-12-11T00:00:00Z')

describe("a team's budget at this pace", () => {
  it('ends where the days so far lead', () => {
    expect(paceOf(budget(20), now)).toMatchObject({ state: 'within', expected: 62 })
    expect(paceOf(budget(28), now)).toMatchObject({ state: 'near', expected: 86.8 })
    expect(paceOf(budget(50), now)).toMatchObject({ state: 'over', expected: 155, end: 1 })
    expect(paceOf(budget(90, { reservedUsd: 10 }), now).state).toBe('at')
  })
  it('does not shout in the first hours of a month, a week or a day', () => {
    expect(paceOf(budget(1), Date.parse('2026-12-01T00:10:00Z')).expected).toBe(31)
    expect(paceOf(budget(1, { period: 'day', resetsAt: '2026-12-12T00:00:00Z' }), now).expected).toBe(24)
    expect(paceOf(budget(7, { period: 'week', resetsAt: '2026-12-14T00:00:00Z' }), now).expected).toBe(12.25)
  })
  it('says why calls are blocked', () => {
    const say = (b: TeamBudget) => paceWords(b, paceOf(b, now))
    expect(say(budget(100))).toBe('Its calls are blocked until Jan 1.')
    expect(say(budget(95, { reservedUsd: 5 }))).toContain('Calls in progress hold the rest')
    expect(say(budget(0, { limitUsd: 0 }))).toBe('A $0 budget: all its calls are blocked.')
    expect(say(budget(50))).toBe('About $155.00 by Jan 1 at this pace. Calls stop at $100.00.')
  })
  it('puts the teams that need a look first', () => {
    const teams = [{ name: 'Fine', budget: budget(5) }, { name: 'Full', budget: budget(100) }, { name: 'Fast', budget: budget(60) }, { name: 'Also fine', budget: budget(9) }]
    expect(byNeed(teams, now).map((one) => one.name)).toEqual(['Full', 'Fast', 'Also fine', 'Fine'])
  })
})
