import type { LivePlan, Plan } from '@shared/rest/billing'
import { day, usd } from './format'

// What a plan costs and when it is paid next, as Billing says it.

/** Of the plan a subscription holds: "$75.00 a month for 3 seats". Empty: the list of plans has no price for it. */
export function costWords(live: LivePlan, plans: readonly Plan[]): string {
  const plan = plans.find((one) => one.key === live.plan)
  const price = Number(plan?.prices.find((one) => one.interval === live.interval)?.amountUsd || NaN)
  if (!plan || !Number.isFinite(price)) return `Billed ${live.interval}ly`
  if (!plan.perSeat) return `${usd(price)} a ${live.interval}`
  return live.seats ? `${usd(price * live.seats)} a ${live.interval} for ${live.seats} ${live.seats === 1 ? 'seat' : 'seats'}` : `${usd(price)} a ${live.interval} for each seat`
}

/** What waits for the period's end, or nothing. */
export function waiting(live: LivePlan, plans: readonly Plan[]): string {
  const to = live.pending
  if (live.ends || to?.plan === 'free') return `Your plan ends on ${day(live.ends || to!.at)}.`
  if (!to) return ''
  const name = plans.find((p) => p.key === to.plan)?.name
  if (to.plan !== live.plan) return `Your plan changes${name ? ` to ${name}` : ''} on ${day(to.at)}.`
  if (to.interval && to.interval !== live.interval) return `Your plan is billed ${to.interval}ly from ${day(to.at)}.`
  return to.seats && to.seats !== live.seats ? `Your plan goes down to ${to.seats} seat${to.seats === 1 ? '' : 's'} on ${day(to.at)}.` : `A change is scheduled for ${day(to.at)}.`
}

/** "$25", and cents only where there are some: a price on a card. */
export const priceWords = (amount: string) => usd(Number(amount)).replace(/\.00$/, '')
