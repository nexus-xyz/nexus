import { expect, test } from 'vitest'
import { budgetOf } from './budget'
import { lookOf } from './look'
import { planUse, warningOf, warningWords } from './plan'

const spend = { budgetUsd: 30, spentUsd: 20.97, reservedUsd: 0, remainingUsd: 9.03, period: 'month' as const }
const own = { userId: 'u', name: 'Ada', limitUsd: 50 as number | null, spentUsd: 12.5, atLimit: false, reservedUsd: 0, source: 'own', role: 'owner', limitManager: false }
const now = new Date('2026-12-12T10:00:00Z')

test('an owner sees their own month, never the organization’s', () => {
  expect(budgetOf(spend, own, now)).toEqual({ figure: '$37.50', rest: 'left of your $50', left: 75, caption: 'Your budget · resets Jan 1', resets: 'Jan 1' })
  expect(budgetOf(spend, { ...own, limitUsd: null }, now)).toEqual({ figure: '$12.50', rest: 'spent this month', caption: 'No personal limit · resets Jan 1' })
  // Their month is not read yet: no number of somebody else in its place.
  expect(budgetOf(spend, undefined, now)).toBeUndefined()
  expect(budgetOf(undefined, own, now)).toBeUndefined()
})

test('a member sees what is left for them', () => {
  expect(budgetOf({ ...spend, budgetUsd: null, remainingUsd: 1.25, resetsAt: '2026-12-01T00:00:00Z' }, undefined, now)).toEqual({ figure: '$1.25', rest: 'left for you', caption: 'Your budget · resets Dec 1', resets: 'Dec 1' })
})

test('a plan has a hollow ring and no number, while nothing says how much of it is used', () => {
  const plan = lookOf({ via: 'subscription', plan: 'Claude', budget: undefined })
  expect(plan).toMatchObject({ mark: 'plan', hint: "Billed to your Claude plan. Its usage isn't available." })
  expect([plan.left, plan.text, plan.low]).toEqual([undefined, undefined, undefined])
})

test('a plan that stopped the session is empty, in red', () => {
  expect(lookOf({ via: 'subscription', plan: 'Claude', budget: undefined, limited: true })).toMatchObject({ left: 0, low: true, hint: 'Your Claude plan is used up.' })
})

test('a budget has a wallet and its numbers in the hint', () => {
  expect(lookOf({ via: 'gateway', plan: 'Claude', budget: budgetOf(spend, own, now) })).toMatchObject({ mark: 'budget', hint: 'Your budget: $37.50 left of your $50. Limits on your own plans are separate.' })
  expect(lookOf({ via: 'gateway', plan: 'Claude', budget: budgetOf(spend, { ...own, limitUsd: null }, now) }).text).toBeUndefined()
  expect(lookOf({ via: undefined, plan: 'Claude', budget: undefined }).mark).toBe('checking')
})

test('a plan shows the limit that ends it first, of the account that pays', () => {
  const at = now.getTime()
  const limit = (label: string, usedPercent: number, more = {}) => ({ label, usedPercent, resetsAt: '2026-12-14T09:00:00Z', ...more })
  const agents = [
    {
      agent: 'claude',
      accounts: [
        { id: '', state: 'signedIn', limits: [limit('Session', 20), limit('Weekly', 90)] },
        { id: 'a_2', state: 'signedIn', starts: true, limits: [limit('Session', 97, { resetsAt: '2026-12-12T09:00:00Z' }), limit('Weekly', 0), limit('Weekly · Opus', 99, { models: ['opus'] })] },
        { id: 'a_3', state: 'signedIn' },
      ],
    },
  ] as unknown as Parameters<typeof planUse>[0]
  const own = planUse(agents, 'claude', '', at)
  expect(own).toMatchObject({ left: 10, low: true, words: expect.stringMatching(/^Week: 10% left, resets Mon at /) as string })
  expect(lookOf({ via: 'subscription', plan: 'Claude', use: own, budget: undefined })).toMatchObject({ text: '10% left', low: true })
  // A new session: the account it starts on. Its first window was reset since, and one model's limit is not the plan's.
  expect(planUse(agents, 'claude', undefined, at)).toMatchObject({ left: 100, low: false, account: { id: 'a_2' }, limits: [{ name: 'Week', left: 100 }, { name: 'Week · Opus', left: 1 }] })
  // With that model it is the one that counts, and the card lists it either way.
  expect(planUse(agents, 'claude', undefined, at, 'claude-opus-5-6')).toMatchObject({ left: 1, low: true, first: { name: 'weekly Opus limit' } })
  // Nobody says it: no number.
  for (const none of [planUse(agents, 'claude', 'a_3', at), planUse(agents, 'claude', 'gone', at), planUse(agents, 'codex', undefined, at), planUse(undefined, 'claude', undefined, at)]) expect(none).toBeUndefined()
})

test('the warning over the message box names the limit, and a used up one is another warning', () => {
  const at = Date.parse('2026-12-12T10:00:00Z')
  const of = (usedPercent: number, label = 'Weekly') => planUse([{ agent: 'claude', accounts: [{ id: '', state: 'signedIn', limits: [{ label, usedPercent }] }] }] as unknown as Parameters<typeof planUse>[0], 'claude', '', at)!
  expect(warningWords('Claude', of(94), at)).toBe('6% of your Claude weekly limit is left.')
  expect(warningWords('Claude', of(100, 'Session'), at)).toBe('Your Claude 5-hour limit is used up.')
  expect(warningOf('claude', '', of(94))).not.toBe(warningOf('claude', '', of(100)))
})
