import { describe, expect, it } from 'vitest'
import type { Agent, AgentRoute } from './agents'
import { planLocked } from './agentsWords'

const route = (route: AgentRoute['route'], more: Partial<AgentRoute> = {}): AgentRoute => ({ route, available: true, plan: '', reason: '', access: '', provider: '', ...more })
const codex = (gateway: Partial<AgentRoute>, on: Agent['route'] = 'gateway'): Agent => ({ agent: 'codex', name: 'Codex', install: '', route: on, from: 'default', routes: [route('gateway', gateway), route('subscription', { plan: 'ChatGPT', available: false, reason: 'Turned off.' })] })

describe('a plan', () => {
  it('says why a plan is locked', () => {
    expect(planLocked(codex({}), true)).toBe('Turned off.')
    const open = codex({})
    open.routes[1] = route('subscription')
    expect(planLocked(open, true)).toBe('')
    expect(planLocked(open, false)).toBe("Your organization doesn't allow personal plans.")
  })
})
