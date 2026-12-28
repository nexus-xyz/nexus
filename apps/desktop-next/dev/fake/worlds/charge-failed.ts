import type { World } from '../world'
import base from './default'

// Pay as you go, whose last charge the bank declined.

export default {
  ...base,
  rest: { billing: { afterTheFact: { enabled: true, limitUsd: '200.00', monthSpentUsd: '112.40', phase: 'failed', failed: { at: '2026-12-24T09:00:00Z', reason: 'declined' }, pending: false, unpaidUsd: '62.40', owedUsd: '62.40', chargeUsd: null, thresholdUsd: '50.00' } } },
} satisfies World
