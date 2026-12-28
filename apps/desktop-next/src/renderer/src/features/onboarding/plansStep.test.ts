import { expect, test } from 'vitest'
import type { Agent, AgentRoute } from '@shared/rest/agents'
import type { PlanMaker } from '@/models/plans'
import { toPlans, without } from './plansStep'

const maker = (agent: string, rest: Partial<PlanMaker> = {}): PlanMaker => ({ agent, plan: 'Claude', name: 'Claude Code', missing: false, signsIn: true, adds: true, accounts: [], ...rest })
const ana = { id: '', email: 'ana@acme.com', plan: 'Claude Max', connected: false, starts: true }

const route = (kind: AgentRoute['route'], rest: Partial<AgentRoute> = {}): AgentRoute => ({ route: kind, available: true, plan: '', reason: '', access: 'nexus', provider: '', ...rest })
const agent = (id: string, from: string, now: Agent['route'] = 'gateway'): Agent => ({ agent: id, name: id, install: '', route: now, from, routes: [route('gateway'), route('subscription', { plan: id })] })

test('a connected plan pays, and who pays by choice stays', () => {
  const makers = [maker('claude', { accounts: [{ ...ana, connected: true }] }), maker('codex', { accounts: [ana] })]
  const changes = (from: string, joined: string[] = [], plansAllowed = true) => toPlans({ plansAllowed, agents: [agent('claude', from), agent('codex', from)] }, makers, joined).map(({ agent }) => agent)
  // Codex is signed in here, and nobody connected it.
  expect(changes('default')).toEqual(['claude'])
  expect(changes('preference')).toEqual([])
  expect(changes('organization')).toEqual([])
  expect(changes('preference', ['claude'])).toEqual(['claude'])
  expect(changes('default', ['claude'], false)).toEqual([])
})
test('the line under the list says only what is so', () => {
  const access = (kind: string, available = true) => ({ plansAllowed: true, agents: [{ ...agent('claude', 'default'), routes: [route('gateway', { access: kind, available })] }] })
  expect(without(access('nexus'))).toContain('Nexus credits')
  expect(without(access('byok'))).toContain('organization')
  expect(without(access('nexus', false))).toBeUndefined()
  expect(without(undefined)).toBeUndefined()
})
