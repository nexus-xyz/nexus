import type { World } from '../world'
import base from './default'

// The last days of a free period from a partner code, with no card on file.

const DAY = 86_400_000
export default {
  ...base,
  rest: {
    billing: {
      plan: null,
      paymentMethod: null,
      trial: { source: 'partner_code', plan: 'teams_plus', seats: 10, startsAt: new Date(Date.now() - 85 * DAY).toISOString(), endsAt: new Date(Date.now() + 5 * DAY).toISOString(), hasCard: false, choice: null },
      planAllowance: { resetAt: '2027-01-01T00:00:00Z', ai: { includedUsd: '20.00', usedUsd: '17.20', leftUsd: '2.80' }, cloud: { includedHours: 400, usedHours: 212, leftHours: 188 } },
    },
  },
} satisfies World
