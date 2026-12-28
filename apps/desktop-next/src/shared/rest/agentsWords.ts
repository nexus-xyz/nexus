import type { Agent } from './agents'

/** Why the person's own plan is locked. Empty: it is not. */
export function planLocked(agent: Agent, plansAllowed: boolean): string {
  const plan = agent.routes.find((r) => r.route === 'subscription')
  if (!plan || (plan.available && plansAllowed)) return ''
  return plan.reason || "Your organization doesn't allow personal plans."
}
