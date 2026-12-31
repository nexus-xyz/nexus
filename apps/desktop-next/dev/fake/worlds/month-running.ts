import type { World } from '../world'
import base, { running } from './month-offered'

// The same person, once the card is saved: the month runs, and renews by itself.

export default {
  ...base,
  rest: {
    ...base.rest,
    billing: { ...base.rest.billing, plan: { plan: 'plus', status: 'trialing', interval: 'month', seats: 1, currentPeriodEnd: running.endsAt, cancelAtPeriodEnd: false, pendingChange: null }, paymentMethod: { brand: 'visa', last4: '4242', expMonth: 8, expYear: 2028 } },
    month: running,
  },
} satisfies World
