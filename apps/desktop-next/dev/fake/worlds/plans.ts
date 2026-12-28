import { agents, work } from '../accounts'
import type { World } from '../world'
import empty from './empty'

const plan = (agent: string, name: string, plan: string, install: string) => ({
  agent,
  name,
  install,
  route: 'gateway',
  from: 'default',
  routes: [{ route: 'gateway', available: true, access: 'nexus' }, { route: 'subscription', available: true, plan }],
})

/** The first day. Claude is connected on this computer already, and ChatGPT could be. */
export default {
  ...empty,
  local: { ...empty.local, agents: agents([work], []) },
  rest: { agentsHere: ['claude', 'codex'], agents: { agentSubscriptions: true, agents: [plan('claude', 'Claude Code', 'Claude', 'npm i -g @anthropic-ai/claude-code'), plan('codex', 'Codex', 'ChatGPT', 'npm i -g @openai/codex')] } },
} satisfies World
