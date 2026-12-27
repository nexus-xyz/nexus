import type { World } from '../world'
import base from './default'

// A plan whose hours are nearly used, few credits left, auto top-up turned off by a declined card, and a backup card.

const now = new Date()
export default {
  ...base,
  rest: {
    billing: {
      credits: { purchasedUsd: '50.000000', remainingUsd: '4.120000' },
      autoTopup: { enabled: false, belowUsd: '10.00', addUsd: '25.00', offReason: 'declined' },
      paymentMethod: { brand: 'visa', last4: '4242', expMonth: now.getMonth() + 1, expYear: now.getFullYear() },
      additionalPaymentMethod: { brand: 'mastercard', last4: '4444', expMonth: 8, expYear: 2030 },
      planAllowance: { resetAt: '2027-01-01T00:00:00Z', ai: { includedUsd: '20.00', usedUsd: '17.20', leftUsd: '2.80' }, cloud: { includedHours: 120, usedHours: 41.5, leftHours: 78.5 } },
    },
  },
} satisfies World
