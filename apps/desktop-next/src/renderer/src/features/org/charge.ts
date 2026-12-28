import type { AfterTheFact } from '@shared/rest/billing'
import { usd } from './format'

// What pay as you go says when a charge runs, failed or waits for someone (today's app: billing_after.rs).

export interface ChargeNotice {
  title: string
  body?: string
  /** `fix`: save a card again. `confirm`: the bank's page. `another`: a second card. */
  action?: 'fix' | 'confirm' | 'another'
  /** Calls that the card pays are stopped. */
  stops: boolean
}

const WHY: Record<string, string> = {
  declined: 'the card was declined',
  authentication_required: 'the bank wants the cardholder to confirm it',
  payment_failed: 'the payment failed',
  no_payment_method: 'no payment method is on file',
  disputed: 'a payment on the card was disputed',
}
/** " of $12.00", or nothing under a cent: no text says "$0.00". */
const of = (amount: number) => (amount >= 0.01 ? ` of ${usd(amount)}` : '')

/** An older server names no phase: then the other fields say it. */
export function phaseOf(a: AfterTheFact): string {
  if (['closed', 'disputed', 'needs_confirmation', 'retrying', 'failed', 'charging', 'on', 'off_owing', 'off'].includes(a.phase)) return a.phase
  if (a.failed === 'disputed') return 'disputed'
  if (a.failed === 'authentication_required') return 'needs_confirmation'
  if (a.failed) return a.pending ? 'retrying' : 'failed'
  return a.pending ? 'charging' : a.enabled ? 'on' : a.unpaidUsd > 0 ? 'off_owing' : 'off'
}

const KEEPS = 'Credits and your own keys still work.'

export function chargeNotice(a: AfterTheFact, minFinalUsd: number): ChargeNotice | undefined {
  // Once it is off, one last charge is all that is left: nothing stops.
  const last = !a.enabled
  const charge = `The ${last ? 'final' : 'last'} charge${of(a.unpaidUsd)}`
  const said = (title: string, paused: string, afterIt: string, action: ChargeNotice['action']): ChargeNotice => ({ title, body: last ? afterIt : `${paused} ${KEEPS}`, action, stops: !last })
  switch (phaseOf(a)) {
    case 'failed':
      return said(`${charge} didn't go through${a.failed && WHY[a.failed] ? `: ${WHY[a.failed]}` : ''}.`, 'Models that run on Nexus credits are paused until a charge goes through.', 'Nothing else runs on the card.', 'fix')
    case 'retrying':
      return said(`${charge} didn't go through. Nexus is trying it again now.`, "Models that run on Nexus credits stay paused until it's paid.", 'Nothing else runs on the card.', 'fix')
    case 'needs_confirmation':
      return said(`The ${last ? 'final charge' : 'charge'}${of(a.unpaidUsd)} needs the cardholder's confirmation.`, 'Until then, models that run on Nexus credits are paused.', "Confirm it on the bank's page.", 'confirm')
    case 'disputed':
      return said('A payment on the card was disputed.', 'Models that run on Nexus credits are paused until you add another card.', 'Add another card so the final charge goes through.', 'another')
    case 'charging':
      return { title: `${last ? 'The final charge' : 'A charge'}${of(a.chargeUsd)} is going through.`, stops: false }
    case 'off_owing':
      return { title: a.unpaidUsd >= minFinalUsd ? `A final charge of ${usd(a.unpaidUsd)} runs once open calls end.` : `Less than ${usd(minFinalUsd)} of usage is unpaid. It stays unpaid until pay as you go is on again.`, stops: false }
    default:
      return undefined
  }
}

export const ACTIONS = { fix: 'Fix payment', confirm: 'Confirm payment', another: 'Add another card' }

/** What an empty list of receipts says: a usage that was not charged yet is not nothing. */
export function noReceipts(a: AfterTheFact | null): string {
  if (a && phaseOf(a) === 'on' && a.unpaidUsd >= 0.01 && a.unpaidUsd < a.thresholdUsd) return `No payments yet. ${usd(a.unpaidUsd)} of usage is unpaid. Nexus charges the card when it reaches ${usd(a.thresholdUsd)}.`
  return 'No payments yet. Credits you buy and charges for usage show here.'
}

/** Billing is off on this server: it has no such path, or no Stripe (today's app: billing/model.rs `billing_off`). */
export function isOff(error: unknown): boolean {
  const { status, code } = typeof error === 'object' && error !== null ? (error as { status?: unknown; code?: unknown }) : {}
  return status === 404 || code === 'not_configured'
}

/** "Each $50.00 of unpaid usage is one charge": how often the card is charged. */
const each = ({ thresholdUsd }: AfterTheFact) => (thresholdUsd ? `each time ${usd(thresholdUsd)} is unpaid` : 'as you use it')
/** Under "Pay as you go". */
export const payAsYouGo = (a: AfterTheFact) => (a.enabled ? `${usd(a.monthSpentUsd)} used of ${usd(a.limitUsd)} this month. The card is charged ${each(a)}.` : 'When credits run out, charges your card for what you use, up to a monthly limit.')
/** Before it is turned on. */
export const payAsYouGoAsk = (a: AfterTheFact, card: string) => `Credits pay first. After them, Nexus charges ${card} ${each(a)}, at most ${usd(a.limitUsd)} a month. At the limit, AI that Nexus runs stops until next month or a higher limit.`
