import { expect, it } from 'vitest'
import type { AgentAccount, AgentStatus } from '@shared/nexus-kit/protocol/types'
import { menuPlans, nearLimit } from './planRows'

const NOW = Date.parse('2027-01-04T12:00:00Z')
const later = new Date(NOW + 3_600_000).toISOString()
const account = (rest: Partial<AgentAccount> = {}): AgentAccount => ({ id: '', state: 'signedIn', plan: 'Claude Max', limits: [{ label: 'Session', usedPercent: 40, resetsAt: later }], ...rest })
const status = (rest: Partial<AgentStatus>): AgentStatus => ({ agent: 'claude', name: 'Claude Code', plan: 'Claude', ...rest }) as AgentStatus

it('lists the accounts signed in here, the most used first', () => {
  const plans = menuPlans(
    [
      status({ accounts: [account({ id: 'a', email: 'ana@acme.com' }), account({ id: 'b', email: 'ana@home.com', limits: [{ label: 'Session', usedPercent: 90 }] }), account({ id: 'c', state: 'signedOut' })] }),
      status({ agent: 'codex', plan: 'ChatGPT', accounts: [account({ plan: null, limits: [] })] }),
      status({ agent: 'grok', plan: null, accounts: [account()] }),
    ],
    NOW,
  )
  expect(plans.map(({ name, first }) => [name, first?.used])).toEqual([
    ['Claude Max · ana@home.com', 90],
    ['Claude Max · ana@acme.com', 40],
    ['ChatGPT plan', undefined],
  ])
})

it('takes the plan limit that ends first over one of a single model, and tells a failed read', () => {
  const [one] = menuPlans([status({ accounts: [account({ limits: [{ label: 'Weekly', usedPercent: 30 }, { label: 'Session', usedPercent: 50 }, { label: 'Weekly Opus', usedPercent: 99, models: ['opus'] }] })] })], NOW)
  expect(one?.first?.name).toBe('5 hours')
  expect(one?.limits).toHaveLength(3)
  expect(menuPlans([status({ accounts: [account({ limits: [], problem: 'denied' })] })], NOW)[0]?.failed).toBe(true)
})

it('is near a limit when an account has little left or none', () => {
  const near = (usedPercent: number) => nearLimit(menuPlans([status({ accounts: [account({ limits: [{ label: 'Session', usedPercent }] })] })], NOW))
  expect([near(50), near(90), near(100)]).toEqual([false, true, true])
})
