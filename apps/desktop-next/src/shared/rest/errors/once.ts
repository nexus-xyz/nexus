import { newIdempotencyKey } from '../../nexus-kit/idempotency-key'
import type { Rest } from '../api'

/** Told once, for up to 5 seconds, also while the page closes. No answer and no refusal of it matters to anybody. */
export const once = (rest: Rest) => ({
  tell: async (path: string, body: unknown): Promise<void> => {
    const headers = { ...rest.headers('POST', path), 'content-type': 'application/json', 'idempotency-key': newIdempotencyKey() }
    await fetch(`${rest.base}${path}`, { method: 'POST', headers, body: JSON.stringify(body), signal: AbortSignal.timeout(5_000), cache: 'no-store', keepalive: true }).then((answer) => answer.body?.cancel(), () => {})
  },
})
