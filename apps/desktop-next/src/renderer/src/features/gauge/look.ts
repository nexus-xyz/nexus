import type { Budget } from './budget'
import type { PlanUse } from './plan'

export interface GaugeLook {
  /** A plan has a ring, a budget a wallet. */
  mark: 'checking' | 'plan' | 'budget'
  /** Of the plan, 0 to 100. Undefined: nothing says it, and the ring is hollow. */
  left?: number
  low?: boolean
  text?: string
  hint: string
}

/** `via`: who pays. `plan`: "Claude". `use`: what is left of it, if anybody says. `limited`: the plan's limit stopped this session. */
export function lookOf({ via, plan, use, budget, limited }: { via: 'gateway' | 'subscription' | undefined; plan: string; use?: PlanUse; budget: Budget | undefined; limited?: boolean }): GaugeLook {
  if (!via) return { mark: 'checking', hint: 'Loading billing…' }
  if (via === 'subscription') {
    if (limited) return { mark: 'plan', left: 0, low: true, hint: `Your ${plan} plan is used up.` }
    if (use) return { mark: 'plan', left: use.left, low: use.low, text: use.left ? `${use.left}% left` : 'Used up', hint: `Billed to your ${plan} plan. ${use.words}.` }
    return { mark: 'plan', hint: `Billed to your ${plan} plan. Its usage isn't available.` }
  }
  return {
    mark: 'budget',
    hint: `${budget ? `Your budget: ${budget.figure} ${budget.rest}.` : 'Your budget.'} Limits on your own plans are separate.`,
  }
}
