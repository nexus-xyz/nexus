import type { PlanLimit } from '@shared/nexus-kit/protocol/types'
import { resetsOn } from '@shared/view-models'

// How much of a plan's limits is used. Every place shows it the same way: what is USED, never what is left. `left`
// stays for the choices made on it (which limit ends first, which account has room).

export interface LimitLeft {
  /** "5 hours", "Week", "Week · Fable" */
  name: string
  /** 0 to 100, whole. 0 only when nothing is left. */
  left: number
  /** 0 to 100, whole: 100 - `left`. 100 only when it is used up. */
  used: number
  low: boolean
  /** "today at 5:20 PM" */
  resets?: string
  /** The same in short: "5:20 PM", "Fri", "Jan 4" */
  back?: string
  resetsAt?: number
}

const LOW = 15
const DAY = 86_400_000
const NAMES: Record<string, string> = { Session: '5 hours', Weekly: 'Week' }
const nameOf = (label: string) => NAMES[label] ?? label.replace(/^Weekly\b/, 'Week')

function shortly(at: number, now: number): string {
  const part = (options: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat('en-US', options).format(at).replace(/\s/g, ' ')
  if (at - now < DAY) return part({ hour: 'numeric', minute: '2-digit', hour12: true })
  return at - now < 7 * DAY ? part({ weekday: 'short' }) : part({ month: 'short', day: 'numeric' })
}

function leftOne({ label, usedPercent, resetsAt }: PlanLimit, now: number): LimitLeft {
  const at = resetsAt ? Date.parse(resetsAt) : undefined
  // Rounded, a last bit is not nothing.
  const left = usedPercent >= 100 ? 0 : Math.min(100, Math.max(1, 100 - Math.round(usedPercent)))
  return { name: nameOf(label), left, used: 100 - left, low: left <= LOW, ...(at && { resets: resetsOn(at, now), back: shortly(at, now), resetsAt: at }) }
}
/** A limit that was reset since it was read says nothing any more. */
const counts = (now: number) => ({ resetsAt, usedPercent }: PlanLimit) => Number.isFinite(usedPercent) && !(resetsAt && Date.parse(resetsAt) <= now)

/** The limits of the whole plan, as its maker lists them. Empty: nobody says. */
export const planLimits = (limits: readonly PlanLimit[] = [], now: number): LimitLeft[] => limits.filter(({ models }) => !models?.length).filter(counts(now)).map((one) => leftOne(one, now))

/** All that its maker lists: those of the whole plan, then those of single models. */
export const allLimits = (limits: readonly PlanLimit[] = [], now: number): LimitLeft[] => [...planLimits(limits, now), ...limits.filter(({ models }) => models?.length).filter(counts(now)).map((one) => leftOne(one, now))]

/** The one of a single model that ends first. The plan can have more left, or less. */
export const modelLimit = (limits: readonly PlanLimit[] = [], model: { id: string; name: string }, now: number): LimitLeft | undefined =>
  tightest(limits.filter(({ models }) => models?.some((one) => one === model.id || model.name.toLowerCase().includes(one.toLowerCase()))).filter(counts(now)).map((one) => leftOne(one, now)))

/** The one that ends first. Of those with nothing left, the one that resets last. */
export const tightest = (of: readonly LimitLeft[]): LimitLeft | undefined =>
  of.reduce<LimitLeft | undefined>((first, one) => (!first || one.left < first.left || (one.left === 0 && first.left === 0 && (one.resetsAt ?? Infinity) > (first.resetsAt ?? Infinity)) ? one : first), undefined)

/** "62% used, resets Fri at 9:00 AM" */
export const limitWords = ({ left, used, resets }: LimitLeft) => [left ? `${used}% used` : 'Used up', resets && `resets ${resets}`].filter(Boolean).join(', ')

const OLD = 30 * 60_000
const ago = new Intl.RelativeTimeFormat('en-US')
/** "2 hours ago", when the numbers were read too long ago to pass for now. */
export function readBefore(at: string | undefined, now: number): string | undefined {
  const past = at ? now - Date.parse(at) : 0
  if (!(past > OLD)) return undefined
  const hours = Math.round(past / 3_600_000)
  return past < 3_600_000 ? ago.format(-Math.floor(past / 60_000), 'minute') : hours < 24 ? ago.format(-hours, 'hour') : ago.format(-Math.round(hours / 24), 'day')
}
