import type { AgentStatus } from '@shared/nexus-kit/protocol/types'
import { allLimits, type LimitLeft, planLimits, readBefore, tightest } from '@/lib/limits'

/** One account of the person's plans, as the person menu lists it. */
export interface MenuPlan {
  key: string
  agent: string
  /** "Claude Max", or "Claude Max · ana@acme.com" when the agent has more than one account here. */
  name: string
  /** The limit that ends first: the plan's own, or else one of a single model. Undefined: nobody says. */
  first?: LimitLeft
  limits: readonly LimitLeft[]
  /** The limits could not be read. */
  failed: boolean
  /** "2 hours ago", when they were read too long ago to pass for now. */
  read?: string
}

/** The accounts signed in on this computer, the most used first. */
export function menuPlans(statuses: readonly AgentStatus[] | undefined, now: number): MenuPlan[] {
  const rows = (statuses ?? [])
    .filter(({ plan }) => plan)
    .flatMap(({ agent, plan, accounts = [] }) => {
      const here = accounts.filter(({ state }) => state === 'signedIn')
      return here.map((one): MenuPlan => {
        const limits = allLimits(one.limits, now)
        const name = one.plan ?? `${plan} plan`
        return {
          key: `${agent}/${one.id}`,
          agent,
          name: here.length > 1 && one.email ? `${name} · ${one.email}` : name,
          first: tightest(planLimits(one.limits, now)) ?? tightest(limits),
          limits,
          failed: !!one.problem && !limits.length,
          read: readBefore(one.limitsAt ?? undefined, now),
        }
      })
    })
  return rows.sort((a, b) => (b.first?.used ?? -1) - (a.first?.used ?? -1))
}

/** Some account is near a limit, or used it up: the person menu's button says so. */
export const nearLimit = (plans: readonly MenuPlan[]) => plans.some(({ first }) => first && (first.low || !first.left))
