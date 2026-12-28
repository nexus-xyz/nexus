import { Refused, type Routes } from '../routes'

const BLOCKS = ['usage_limit', 'credits_out', 'free_start_used', 'payment_failed', 'past_due', 'billing']

export default {
  'POST /v1/notifications/ask-owner': ({ body }) => {
    const { block } = body as { block?: string }
    if (!BLOCKS.includes(block ?? '')) throw new Refused(400, 'invalid_request', `block is one of ${BLOCKS.join(', ')}.`)
  },
} satisfies Routes
