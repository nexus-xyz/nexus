import type { World } from '../world'
import base from './default'

// A plan change that Stripe has not confirmed yet.

export default { ...base, rest: { billing: { planSettlementPending: true, planCancelable: true, credits: { purchasedUsd: '50.000000', remainingUsd: '18.400000' }, paymentMethod: { brand: 'visa', last4: '4242', expMonth: 8, expYear: 2028 }, plan: { plan: 'teams_pro_v4', status: 'active', interval: 'month', seats: 3, currentPeriodEnd: '2027-01-01T00:00:00Z', cancelAtPeriodEnd: false, pendingChange: null } } } } satisfies World
