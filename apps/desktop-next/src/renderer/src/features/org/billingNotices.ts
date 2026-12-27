import type { Billing, CardOnFile } from '@shared/rest/billing'
import { phaseOf } from './charge'
import { usd } from './format'

// What Billing warns of before calls stop (today's app: billing/view.rs, billing/model.rs). A failed charge has its own
// words: charge.ts.

export interface BillingNotice {
  id: 'limit' | 'free' | 'topup' | 'low' | 'card'
  text: string
  /** `card`: save it again on Stripe. `another`: a second card. `credits` and `limit` are changed on this page. */
  action: 'card' | 'another' | 'credits' | 'limit'
}

const BRANDS: Record<string, string> = { amex: 'American Express', jcb: 'JCB', unionpay: 'UnionPay', diners: 'Diners Club' }
/** A card's maker as people write it: Stripe says `visa`. */
export const brand = (name: string) => BRANDS[name] ?? (name.charAt(0).toUpperCase() + name.slice(1) || 'Card')
export const cardName = (card: CardOnFile) => (card.last4 ? `${brand(card.brand)} ending ${card.last4}` : brand(card.brand))

const OFF: Record<string, [string, BillingNotice['action']]> = {
  declined: ['the card was declined', 'card'],
  authentication_required: ['the bank wanted the cardholder to confirm the payment', 'card'],
  payment_failed: ['a payment failed', 'card'],
  no_payment_method: ['no payment method is on file', 'card'],
  disputed: ['a payment on the card was disputed', 'another'],
  refunded: ['a credit purchase was refunded', 'credits'],
}
const NEXT: Record<BillingNotice['action'], string> = {
  card: 'Update the card, then turn it on again.',
  another: 'Add another card, then turn it on again.',
  credits: "Buy credits to keep going, and turn it on again when you're ready.",
  limit: '',
}
const NOTHING = 0.000_001

/** `org`: its name. `now`: a day of the month a card may end in. */
export function billingNotices(b: Billing, org: string, now: Date): BillingNotice[] {
  const found: BillingNotice[] = []
  const { after, topup, credits, card, freeStart: free } = b
  const paysAfter = !!after?.enabled

  if (after && paysAfter && ['on', 'charging'].includes(phaseOf(after)) && (after.leftUsd < 0.01 || (after.refusedUsd !== null && after.leftUsd < after.refusedUsd))) {
    const until = 'until the limit resets next month or goes up. Credits and your own keys still work.'
    const text =
      after.refusedUsd !== null && after.leftUsd >= 0.01
        ? `${org} has ${usd(Math.floor(after.leftUsd * 100) / 100)} left of its ${usd(after.limitUsd)} monthly limit, and a call that may cost ${usd(Math.ceil(after.refusedUsd * 100) / 100)} was refused. Calls like it stop ${until}`
        : `${org} reached its ${usd(after.limitUsd)} monthly limit. Models that the card pays for are paused ${until}`
    found.push({ id: 'limit', text, action: 'limit' })
  }

  const low = !!credits && !topup?.enabled && credits.remainingUsd < (topup?.belowUsd ?? 10)
  const off = topup && !topup.enabled ? OFF[topup.offReason] : undefined
  if (!credits && !paysAfter && b.promotionalUsd < NOTHING && free && free.remainingUsd < NOTHING) found.push({ id: 'free', text: `Your free ${usd(free.grantedUsd)} is used up. Buy credits or pick a plan to keep going.`, action: 'credits' })
  else if (off) found.push({ id: 'topup', text: `Auto top-up is off: ${off[0]}.${low ? ` Credits are under ${usd(topup!.belowUsd)}.` : ''} ${NEXT[off[1]]}`, action: off[1] })
  else if (low && !paysAfter) found.push({ id: 'low', text: `${org}'s credits are under ${usd(topup?.belowUsd ?? 10)}. Auto top-up is off.`, action: 'credits' })

  if (card?.expYear && card.expMonth) {
    const left = (card.expYear - now.getFullYear()) * 12 + card.expMonth - (now.getMonth() + 1)
    if (left <= 0) found.push({ id: 'card', text: left < 0 ? `The ${cardName(card)} has expired, so it can't be charged.` : `The ${cardName(card)} expires this month.`, action: 'card' })
  }
  return found
}
