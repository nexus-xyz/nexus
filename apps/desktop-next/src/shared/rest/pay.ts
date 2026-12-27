import { defineRest } from './api'
import { obj } from './read'

// Who pays the next model call Nexus runs, and asking the owners when nobody does.

/** `block`, as Gateway reads it. */
export type BillingBlock = 'usage_limit' | 'credits_out' | 'free_start_used' | 'payment_failed' | 'past_due' | 'billing'

declare module './api' {
  interface RestApi {
    /** GET /v1/spend, as sent: `nexusPays` and `subsidy` say what the composer tells (features/pay/words.ts). */
    'pay.state': { params: void; result: Record<string, unknown> }
    'pay.ask': { params: { block: BillingBlock }; result: void }
  }
}

export default defineRest<'pay'>({
  'pay.state': async (_p, rest) => obj(await rest.shared('/v1/spend')),
  'pay.ask': async ({ block }, rest) => void (await rest.post('/v1/notifications/ask-owner', { block })),
})
