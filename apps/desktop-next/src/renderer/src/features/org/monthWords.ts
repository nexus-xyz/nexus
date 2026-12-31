import type { LivePlan, Plan, ReferralMonth } from '@shared/rest/billing'
import { day } from './format'
import { priceWords } from './planWords'

/** What Billing says of a free month: what it is, what it costs after, and its one action. */
export function monthWords(month: ReferralMonth, live: LivePlan | null, plans: readonly Plan[]): { title: string; body: string; start?: string } {
  const { state, offer, planName } = month
  if (state === 'offered' && offer) {
    const after = `Then ${priceWords(String(offer.priceUsd))} a month plus any tax, until you cancel. Cancel before that day and you pay nothing.`
    return offer.kind === 'keep'
      ? { title: `Keep ${planName} after your free month`, body: `Free until ${day(offer.firstChargeAt)}. ${after}`, start: `Add card and keep ${planName}` }
      : { title: `A month of ${planName}, free`, body: `Free until ${day(offer.firstChargeAt)}. ${after}`, start: 'Add card and start' }
  }
  if (state === 'waits') return { title: `Your month of ${planName} is saved`, body: `This month's free ones are all taken. You can start yours from ${day(month.startsFrom)}.` }
  const price = plans.find((one) => one.key === live?.plan)?.prices.find((one) => one.interval === 'month')?.amountUsd
  const after = month.renews ? (price ? `Then ${priceWords(price)} a month plus any tax, until you cancel.` : 'Then it renews each month until you cancel.') : 'Then it ends, and nothing is charged.'
  return { title: `Your month of ${planName} has started`, body: `Free until ${day(month.endsAt)}. ${after}` }
}
