import { describe, expect, it } from 'vitest'
import type { Rest } from './api'
import teams, { type TeamBudgets } from './teams'

const budget = (limitUsd: number | null, more = {}) => ({ budget: limitUsd === null ? null : { limitUsd, spentUsd: 4, reservedUsd: 1, period: 'month', resetsAt: '2027-01-01T00:00:00Z', ...more } })
const read = (answers: Record<string, object | Error>) => {
  let running = 0
  let most = 0
  const get = async (path: string) => {
    if (path === '/v1/teams') return { teams: Object.keys(answers).map((slug) => ({ slug, name: slug.toUpperCase() })) }
    most = Math.max(most, ++running)
    await new Promise((go) => setTimeout(go, 1))
    running--
    const answer = answers[path.split('/')[3]!]!
    if (answer instanceof Error) throw answer
    return answer
  }
  return { asked: teams['teams.budgets']!(undefined, { get } as unknown as Rest) as Promise<TeamBudgets>, most: () => most }
}

describe('team budgets', () => {
  it('lists the teams that have one, in their order, four reads at a time', async () => {
    const { asked, most } = read({ a: budget(10), b: budget(null), c: budget(0), d: budget(1), e: budget(2), f: budget(3) })
    expect((await asked).teams.map((one) => [one.name, one.budget.limitUsd])).toEqual([['A', 10], ['C', 0], ['D', 1], ['E', 2], ['F', 3]])
    expect(most()).toBe(4)
  })
  it('names the ones that could not be read, and fails when none could', async () => {
    expect((await read({ a: budget(10), b: new Error('no'), c: budget(5, { period: 'year' }) }).asked).failed).toEqual(['B', 'C'])
    await expect(read({ a: new Error('no') }).asked).rejects.toThrow('no')
  })
})
