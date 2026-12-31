import type { Allowance, Plan, Trial } from '@shared/rest/billing'
import { count, usd } from './format'

// The free period that a partner code gives (today's app: billing/free_period.rs).

const DAY = 86_400_000
/** From this many days before the end, the owner chooses the plan after it. */
const CHOICE_DAYS = 7

const short = (at: string) => new Date(at).toLocaleDateString(undefined, { day: 'numeric', month: 'short' })
/** Started days left: the last day is 1. */
const daysLeft = (trial: Trial, now: number) => Math.ceil(Math.max(0, Date.parse(trial.endsAt) - now) / DAY)
export const runs = (trial: Trial, now: number) => Date.parse(trial.endsAt) > now

export function leftWords(trial: Trial, now: number): string {
  if (new Date(trial.endsAt).toDateString() === new Date(now).toDateString()) return 'Ends today'
  const days = daysLeft(trial, now)
  return days === 1 ? '1 day left' : `${days} days left`
}

/** `teams_plus` is "Teams Plus" where the list of plans does not name it. */
export const planName = (key: string, plans: readonly Plan[]) =>
  plans.find((one) => one.key === key)?.name ??
  key
    .split('_')
    .filter((word) => !/^v\d+$/.test(word))
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join(' ')

export interface Meter {
  label: string
  text: string
  /** Used of what is included, 0 to 1. */
  part: number
}
export function metersOf(a: Allowance | null): Meter[] {
  const hours = (n: number) => count(Math.round(n * 10) / 10)
  return [
    ...(a?.ai && a.ai.included > 0 ? [{ label: 'AI usage', text: `${usd(a.ai.used)} of ${usd(a.ai.included)}`, part: Math.min(1, a.ai.used / a.ai.included) }] : []),
    ...(a?.cloud && a.cloud.included > 0 ? [{ label: 'Cloud hours', text: `${hours(a.cloud.used)} of ${hours(a.cloud.included)} hours`, part: Math.min(1, a.cloud.used / a.cloud.included) }] : []),
  ]
}

/** What to say first when no card is there to pay past what is included. */
export function warning(trial: Trial, meters: readonly Meter[]): string | undefined {
  if (trial.hasCard || !meters.length) return undefined
  const full = meters.filter((one) => one.part >= 1)
  if (full.length) return `${full.length > 1 ? 'AI usage and cloud hours are' : full[0]!.label === 'AI usage' ? 'AI usage is' : 'Cloud hours are'} used up and stopped. Your own keys keep working.`
  const most = Math.floor(Math.max(...meters.map((one) => one.part)) * 100)
  return most >= 80 ? `You've used ${most}% of what's included.` : undefined
}

export const mustChoose = (trial: Trial, now: number) => !trial.choice && runs(trial, now) && daysLeft(trial, now) <= CHOICE_DAYS

const monthly = (key: string, trial: Trial, plans: readonly Plan[]) => {
  const plan = plans.find((one) => one.key === key)
  const price = plan?.prices.find((one) => one.interval === 'month')
  return plan && price && Number(price.amountUsd) > 0 ? { plan, seat: Number(price.amountUsd), total: Number(price.amountUsd) * trial.seats, ai: Number(price.includedUsd) } : undefined
}
const seats = (n: number) => `${count(n)} ${n === 1 ? 'seat' : 'seats'}`

/** "From Mar 1: Teams Plus, $50.00 a month". */
export function chosenWords(trial: Trial, plans: readonly Plan[]): string {
  const name = trial.choice === 'free' ? 'Free' : planName(trial.choice, plans)
  const price = trial.choice === 'free' ? undefined : monthly(trial.choice, trial, plans)
  return `From ${short(trial.endsAt)}: ${name}${price ? `, ${usd(price.total)} a month` : ''}`
}
export const unchosenWords = (trial: Trial) => `If you don't choose, you move to Free on ${short(trial.endsAt)}.`

export interface Choice {
  key: string
  name: string
  current: boolean
  /** A month, over all seats. Undefined: not known. */
  totalUsd?: number
  /** Beside the price: what it is made of. */
  per: string
  /** What each seat has every month. */
  hours: number
  aiUsd: number
  /** What is lost with it. */
  ends?: string
  action: string
  /** What the person approves. Free is saved at once. */
  confirm?: string
}
/** Keep the plan, move to the other paid one, or go to Free. */
export function choicesOf(trial: Trial, plans: readonly Plan[]): Choice[] {
  const paid = (key: string): Choice => {
    const price = monthly(key, trial, plans)
    const name = planName(key, plans)
    const current = key === trial.plan
    return {
      key,
      name,
      current,
      totalUsd: price?.total,
      per: price ? `a month · ${usd(price.seat)} × ${seats(trial.seats)}` : `Billed per seat each month, ${seats(trial.seats)}`,
      hours: price?.plan.includedHours ?? 0,
      aiUsd: price?.ai ?? 0,
      action: current ? `Keep ${name}` : `Move to ${name}`,
      confirm: `${name}, ${seats(trial.seats)}${price ? `, ${usd(price.total)} a month` : ''}. It starts on ${short(trial.endsAt)}, and nothing is charged before.`,
    }
  }
  return [paid(trial.plan), paid(trial.plan === 'teams_plus' ? 'teams_pro' : 'teams_plus'), { key: 'free', name: 'Free', current: false, totalUsd: 0, per: 'a month', hours: 0, aiUsd: 0, ends: `The included AI and cloud hours end on ${short(trial.endsAt)}`, action: 'Move to Free' }]
}
