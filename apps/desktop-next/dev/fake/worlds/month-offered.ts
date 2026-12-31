import type { World } from '../world'
import base from './personal'

// Somebody who came through a friend's link, in their own space: a month of Plus that a card starts.

const month = { plan: 'v4_plus', planName: 'Plus', cardUsed: false, startsFrom: null, renews: false, endsAt: null }
export const running = { ...month, state: 'running', offer: null, endsAt: '2027-01-31T10:00:00Z', renews: true }
export default {
  ...base,
  rest: {
    ...base.rest,
    billing: { plan: null, planCancelable: false, billingProvider: 'autumn', paymentMethod: null, credits: null, promotionalCreditUsd: '0' },
    month: { ...month, state: 'offered', offer: { kind: 'invitee', firstChargeAt: '2027-01-31T10:00:00Z', priceUsdCents: 2000, interval: 'month', terms: '' }, next: running },
  },
} satisfies World
