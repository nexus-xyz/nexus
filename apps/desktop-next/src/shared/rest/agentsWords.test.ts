import { describe, expect, it } from 'vitest'
import type { Agent, AgentRoute } from './agents'
import { paysLine, planLocked } from './agentsWords'

const route = (route: AgentRoute['route'], more: Partial<AgentRoute> = {}): AgentRoute => ({ route, available: true, plan: '', reason: '', access: '', provider: '', ...more })
const codex = (gateway: Partial<AgentRoute>, on: Agent['route'] = 'gateway'): Agent => ({ agent: 'codex', name: 'Codex', install: '', route: on, from: 'default', routes: [route('gateway', gateway), route('subscription', { plan: 'ChatGPT', available: false, reason: 'Turned off.' })] })

describe('who pays', () => {
  it('names the payer as GPUI does', () => {
    expect(paysLine(codex({ access: 'byok', provider: 'openai' }))).toBe("Uses your organization's OpenAI key. Usage counts toward your limits.")
    expect(paysLine(codex({ access: 'nexus' }))).toBe('Uses Nexus credits. Usage counts toward your limits.')
    expect(paysLine(codex({ available: false, provider: 'openai' }))).toBe("Uses your organization's OpenAI key. Nobody has added the key yet, so Codex can't run.")
    expect(paysLine(codex({}, 'subscription'))).toBe("Uses your ChatGPT plan. Nexus records each session but doesn't charge for it.")
  })
  it('says why a plan is locked', () => {
    expect(planLocked(codex({}), true)).toBe('Turned off.')
    const open = codex({})
    open.routes[1] = route('subscription')
    expect(planLocked(open, true)).toBe('')
    expect(planLocked(open, false)).toBe("Your organization doesn't allow personal plans.")
  })
})
