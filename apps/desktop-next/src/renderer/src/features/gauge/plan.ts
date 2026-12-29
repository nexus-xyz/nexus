import type { AgentStatus } from '@shared/nexus-kit/protocol/types'
import { kept } from '@/models/kept'
import { modelName } from '@/lib/format'
import { allLimits, type LimitLeft, limitWords, modelLimit, planLimits, readBefore, tightest } from '@/lib/limits'
import { resetsOn } from '@shared/view-models'

/** What is left of a plan, as the agent's maker told this computer's engine. */
export interface PlanUse {
  /** Of the limit that ends it first, 0 to 100. */
  left: number
  /** 100 - `left`: what is shown. */
  used: number
  low: boolean
  /** "Week: 62% used, resets Fri at 9:00 AM" */
  words: string
  /** That limit: "weekly limit", and when it resets. */
  first: { name: string; resetsAt?: number }
  /** Those of the plan, then those of single models. */
  limits: readonly LimitLeft[]
  account: { id: string; name?: string; plan?: string }
  /** When the numbers were read, if that is long ago. */
  read?: string
}

const NAMES: Record<string, string> = { '5 hours': '5-hour limit', Week: 'weekly limit' }
/** "weekly limit", "weekly Fable limit" */
const limitName = (name: string) => NAMES[name] ?? name.replace(/^Week · (.+)$/, 'weekly $1').concat(' limit')

/**
 * The plan account that pays: `account`, or the one that new sessions start on. Undefined when nobody says what is left
 * of it: then no number is shown. `model`: one with a limit of its own can end before the plan does. A limit that was reset since it was read counts for nothing.
 */
export function planUse(agents: readonly AgentStatus[] | undefined, agent: string | null | undefined, account: string | undefined, now: number, model?: string | null): PlanUse | undefined {
  const all = (agents?.find((one) => one.agent === agent)?.accounts ?? []).filter(({ state }) => state === 'signedIn')
  const own = account === undefined ? (all.find(({ starts }) => starts) ?? all[0]) : all.find(({ id }) => id === account)
  if (!own) return undefined
  const whole = planLimits(own.limits, now)
  // A limit of other models does not end what this one does.
  const mine = model ? modelLimit(own.limits, { id: model, name: modelName(model) }, now) : undefined
  const first = tightest(mine ? [...whole, mine] : whole)
  if (!first) return undefined
  return { left: first.left, used: first.used, low: first.low, words: `${first.name}: ${limitWords(first).replace(/^U/, 'u')}`, first: { name: limitName(first.name), resetsAt: first.resetsAt }, limits: allLimits(own.limits, now), account: { id: own.id, name: own.email ?? undefined, plan: own.plan ?? undefined }, read: own.limitsAt ? readBefore(own.limitsAt, now) : undefined }
}

// ---- The warning over the message box

const DAY = 86_400_000
/** The warnings that the person closed, and until when each stays closed. */
export const useClosedWarnings = kept<number>('plan-warnings')
/** One warning: a limit that runs out is news again. */
export const warningOf = (agent: string, account: string | undefined, { left, first }: PlanUse) => [agent, account ?? '', first.name, !left ? 'out' : 'low'].join('/')
export const closeWarning = (id: string, { first }: PlanUse, now: number) => useClosedWarnings.put(id, first.resetsAt ?? now + DAY)

/** "94% of your Claude weekly limit is used. It resets Friday at 9:00 AM." */
export function warningWords(plan: string, { left, used, first }: PlanUse, now: number): string {
  const says = !left ? `Your ${plan} ${first.name} is used up.` : `${used}% of your ${plan} ${first.name} is used.`
  return first.resetsAt ? `${says} It resets ${resetsOn(first.resetsAt, now)}.` : says
}
