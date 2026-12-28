import { defineRest } from './api'
import { list, obj, str } from './read'

export interface AgentRoute {
  /** `gateway`: Nexus meters and bills. `subscription`: the person's own plan pays. */
  route: 'gateway' | 'subscription'
  available: boolean
  plan: string
  reason: string
  /** On the Gateway route, who is billed: `byok`, `nexus`, or unknown (''). */
  access: string
  provider: string
}
export interface Agent {
  agent: string
  name: string
  install: string
  route: 'gateway' | 'subscription'
  /** `preference` is the person's choice, `organization` the organization's. */
  from: string
  routes: AgentRoute[]
}
export interface AgentAccess {
  plansAllowed: boolean
  agents: Agent[]
}

declare module './api' {
  interface RestApi {
    'agents.access': { params: void; result: AgentAccess }
    'agents.route': { params: { agent: string; route: AgentRoute['route'] }; result: void }
  }
}

const route = (value: unknown) => (value === 'subscription' ? 'subscription' : 'gateway')

export default defineRest<'agents'>({
  'agents.access': async (_p, rest) => {
    const answer = obj(await rest.get('/v1/agents/access'))
    return {
      plansAllowed: answer.agentSubscriptions === true,
      agents: list(answer.agents).flatMap((one) =>
        str(one.agent)
          ? [
              {
                agent: str(one.agent),
                name: str(one.name) || str(one.agent),
                install: str(one.install),
                route: route(one.route),
                from: str(one.from),
                routes: list(one.routes).map((r) => ({ route: route(r.route), available: r.available !== false, plan: str(r.plan), reason: str(r.reason), access: str(r.access), provider: str(r.provider) })),
              },
            ]
          : [],
      ),
    }
  },
  'agents.route': async ({ agent, route }, rest) => void (await rest.put('/v1/agents/access', { [agent]: route })),
})
