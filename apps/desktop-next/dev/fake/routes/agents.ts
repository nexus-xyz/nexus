import { part, Refused, type Routes } from '../routes'

const make = () => ({
  agentSubscriptions: true,
  agents: [
    { agent: 'claude', name: 'Claude Code', install: 'npm i -g @anthropic-ai/claude-code', route: 'subscription', from: 'preference', routes: [{ route: 'gateway', available: true, access: 'byok', provider: 'anthropic' }, { route: 'subscription', available: true, plan: 'Claude' }] },
    { agent: 'codex', name: 'Codex', install: 'npm i -g @openai/codex', route: 'gateway', from: 'default', routes: [{ route: 'gateway', available: true, access: 'nexus', provider: 'openai' }, { route: 'subscription', available: false, plan: 'ChatGPT', reason: 'Your organization turned subscription mode off.' }] },
    { agent: 'opencode', name: 'OpenCode', install: 'npm i -g opencode-ai', route: 'gateway', from: 'default', routes: [{ route: 'gateway', available: false }, { route: 'subscription', available: true, plan: 'OpenCode' }] },
  ],
})

/** Gateway answers only the agents the app says it starts. */
const named = (headers: Record<string, unknown>) => String(headers['x-nexus-agent-launchers'] ?? 'claude,codex').split(',')

// `npm run core:check` asks for this path too (engine.ts), and reads nothing from the answer.
export default {
  'GET /v1/agents/access': ({ world, headers }) => {
    const all = part(world, 'agents', make)
    return { ...all, agents: all.agents.filter((one) => named(headers).includes(one.agent)) }
  },
  'PUT /v1/agents/access': ({ world, body }) => {
    const { agents, agentSubscriptions } = part(world, 'agents', make)
    for (const [agent, route] of Object.entries(body as Record<string, string>)) {
      const found = agents.find((one) => one.agent === agent)
      const to = found?.routes.find((one) => one.route === route)
      if (!found || !to) throw new Refused(400, 'invalid_request', 'No such agent or route.')
      if (route === 'subscription' && !(to.available && agentSubscriptions)) throw new Refused(403, 'forbidden', 'Your organization does not allow personal plans.')
      Object.assign(found, { route, from: 'preference' })
    }
  },
} satisfies Routes
