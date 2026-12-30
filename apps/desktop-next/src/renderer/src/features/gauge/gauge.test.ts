import { expect, test } from 'vitest'
import { lookOf } from './look'
import { planUse, warningOf, warningWords } from './plan'

const now = new Date('2026-12-12T10:00:00Z')

test('nobody says what is left: nothing shows', () => {
  expect(lookOf({ plan: 'Claude' })).toBeUndefined()
})

test('a plan that stopped the session is empty, in red', () => {
  expect(lookOf({ plan: 'Claude', limited: true })).toMatchObject({ left: 0, used: 100, low: true, hint: 'Your Claude plan is used up.' })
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
  expect(own).toMatchObject({ left: 10, used: 90, low: true, words: expect.stringMatching(/^Week: 90% used, resets Mon at /) as string })
  expect(lookOf({ plan: 'Claude', use: own })).toMatchObject({ used: 90, text: '90% used', low: true })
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
  expect(warningWords('Claude', of(94), at)).toBe('94% of your Claude weekly limit is used.')
  expect(warningWords('Claude', of(100, 'Session'), at)).toBe('Your Claude 5-hour limit is used up.')
  expect(warningOf('claude', '', of(94))).not.toBe(warningOf('claude', '', of(100)))
})
