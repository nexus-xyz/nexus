import type { AgentAccess } from '@shared/rest/agents'
import { planLocked } from '@shared/rest/agentsWords'
import { isConnected } from '@/features/plans'
import type { PlanMaker } from '@/models/plans'

/** The agents that run on the person's own plan from now on: those with a connected one. A choice that the person or their
 *  organization made stays, unless the plan was connected here just now. */
export const toPlans = ({ agents, plansAllowed }: AgentAccess, makers: readonly PlanMaker[], joined: readonly string[]) =>
  agents
    .filter((one) => one.route !== 'subscription' && one.routes.some(({ route }) => route === 'subscription') && !planLocked(one, plansAllowed))
    .filter((one) => makers.some((maker) => maker.agent === one.agent && isConnected(maker)) && (joined.includes(one.agent) || one.from === 'default'))
    .map(({ agent }) => ({ agent, route: 'subscription' as const }))

/** The line under the list: what runs without a subscription. Undefined: nothing does yet, or it is not known. */
export function without(access: AgentAccess | undefined): string | undefined {
  const payers = access?.agents.flatMap(({ routes }) => routes.filter(({ route, available }) => route === 'gateway' && available).map((one) => one.access)) ?? []
  if (!payers.length) return undefined
  return payers.every((one) => one === 'byok') ? "No subscription? Continue: your agents use your organization's key." : 'No subscription? Continue with Nexus credits.'
}
