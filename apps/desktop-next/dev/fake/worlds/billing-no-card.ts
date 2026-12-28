import type { World } from '../world'
import base from './default'

// Billing before a card is on file.

export default { ...base, rest: { billing: { pricing: { markupBps: 500, thresholdUsd: '50.00', minPurchaseUsd: '10.00', maxLimitUsd: '1000' }, credits: { purchasedUsd: '0', remainingUsd: '0' }, paymentMethod: null, additionalPaymentMethod: null, autoTopup: { enabled: false, belowUsd: '10.00', addUsd: '25.00' }, afterTheFact: { enabled: false, limitUsd: '200.00', monthSpentUsd: '0.00' } } } } satisfies World
