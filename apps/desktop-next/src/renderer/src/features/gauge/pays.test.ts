import { expect, test } from 'vitest'
import { payChoices } from './pays'

const agent = { agent: 'opencode', name: 'OpenCode', install: '', route: 'subscription' as const, from: '', routes: [
  { route: 'gateway' as const, available: false, plan: '', reason: '', access: '', provider: '' },
  { route: 'subscription' as const, available: true, plan: 'OpenCode', reason: '', access: '', provider: '' },
] }

test('a locked way to pay stays listed and says why', () => {
  expect(payChoices(agent, true, 'Acme')).toEqual([
    { route: 'gateway', name: 'Acme budget', why: 'OpenCode only runs on its own plan' },
    { route: 'subscription', name: 'OpenCode plan', why: undefined },
  ])
  expect(payChoices(agent, false, 'Acme')[1]!.why).toBe('Off for Acme')
})
