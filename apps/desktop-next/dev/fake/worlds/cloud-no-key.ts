import type { World } from '../world'
import plan from './cloud-plan'

const agent = (agent: string, name: string, plan: string, provider: string) => ({ agent, name, install: '', route: 'subscription', from: 'default', routes: [{ route: 'gateway', available: false, access: null, provider }, { route: 'subscription', available: true, plan }] })

/** As cloud-plan, and the organization has no provider key: only a plan can pay for Claude Code and Codex. */
export default { ...plan, rest: { ...plan.rest, agents: { agentSubscriptions: true, agents: [agent('claude', 'Claude Code', 'Claude', 'anthropic'), agent('codex', 'Codex', 'ChatGPT', 'openai')] } } } satisfies World
