import type { Billing, LivePlan } from '@shared/rest/billing'
import { usd } from './format'

/** "20% off until 9 Mar 2027". The end is a UTC day, as on the receipts. */
export function discountWords({ percentOff, amountOff, currency, endsAt }: NonNullable<LivePlan['discount']>) {
  const code = (currency || 'usd').toUpperCase()
  const off = percentOff > 0 ? `${percentOff}% off` : code === 'USD' ? `${usd(Number(amountOff))} off` : `${amountOff} ${code} off`
  return endsAt ? `${off} until ${new Date(endsAt).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' })}` : off
}

export const holdWords: Record<NonNullable<Billing['planHold']>, string> = {
  settling: 'Your plan is still updating. You can change it when that is done.',
  unavailable: "You can't change plans right now. Try again later.",
}
