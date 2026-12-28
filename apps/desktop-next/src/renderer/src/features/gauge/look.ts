import type { PlanUse } from './plan'

export interface GaugeLook {
  /** Of the plan, 0 to 100. */
  left: number
  low: boolean
  text: string
  hint: string
}

/** `plan`: "Claude". `use`: what is left of it. `limited`: its limit stopped this session. Undefined: nobody says what is left, and nothing is shown. */
export function lookOf({ plan, use, limited }: { plan: string; use?: PlanUse; limited?: boolean }): GaugeLook | undefined {
  if (limited) return { left: 0, low: true, text: 'Used up', hint: `Your ${plan} plan is used up.` }
  return use && { left: use.left, low: use.low, text: use.left ? `${use.left}% left` : 'Used up', hint: `Your ${plan} plan. ${use.words}.` }
}
