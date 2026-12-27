import type { Agent } from '@shared/rest/agents'

export interface PayChoice {
  route: 'gateway' | 'subscription'
  name: string
  /** Why it is locked. */
  why?: string
}

/** A start's or a session's `provider` as Gateway names it. Undefined: it does not say. */
export const routeOf = (provider: string | null | undefined) => (provider?.startsWith('subscription') ? 'subscription' : provider === 'nexus' ? 'gateway' : undefined)

/** The ways to pay for `agent`, in the desktop app's words. A locked one stays listed with its reason. */
export function payChoices(agent: Agent, plansAllowed: boolean, org: string): PayChoice[] {
  const [gateway, plan] = (['gateway', 'subscription'] as const).map((route) => agent.routes.find((one) => one.route === route))
  const choices: PayChoice[] = []
  if (gateway) choices.push({ route: 'gateway', name: org ? `${org} budget` : 'Your Nexus budget', why: gateway.available ? undefined : gateway.reason || `${agent.name} only runs on its own plan` })
  if (plan) choices.push({ route: 'subscription', name: `${plan.plan || agent.name} plan`, why: !plansAllowed ? `Off for ${org || 'your organization'}` : plan.available ? undefined : plan.reason || `Sign in to your ${plan.plan || agent.name} on this computer first` })
  return choices
}
