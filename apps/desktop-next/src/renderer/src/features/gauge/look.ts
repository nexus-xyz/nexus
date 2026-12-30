import type { PlanUse } from './plan'

export interface GaugeLook {
  /** Of the plan, 0 to 100. Drives the choices; what shows is `used`. */
  left: number
  /** Of the plan, 0 to 100: what the ring fills with. */
  used: number
  low: boolean
  text: string
  hint: string
}

/** `plan`: "Claude". `use`: how much of it is used. `limited`: its limit stopped this session. Undefined: nobody says how much is used, and nothing is shown. */
export function lookOf({ plan, use, limited }: { plan: string; use?: PlanUse; limited?: boolean }): GaugeLook | undefined {
  if (limited) return { left: 0, used: 100, low: true, text: 'Used up', hint: `Your ${plan} plan is used up.` }
  return use && { left: use.left, used: use.used, low: use.low, text: use.left ? `${use.used}% used` : 'Used up', hint: `Your ${plan} plan. ${use.words}.` }
}
