import { resourceOf } from './etag'
import { newIdempotencyKey } from './nexus-kit/idempotency-key'

// A Gateway that enforces it refuses a POST without `Idempotency-Key` (428, its preconditions.rs). One call of this
// client is one act of a person: the client sends it once, and whoever repeats that request (the website's relay after
// a 401) sends the same headers, so the same key. A second press is a new call and gets a new key.

/** The POSTs that Gateway takes without a key (its `KEY_OPTIONAL`): a key would only store an answer for each. */
const OPTIONAL = /^\/v1\/(auth\/(device|token|logout)|agents\/check|policies\/test|presence|threads\/[^/]+\/presence|cloud\/machines\/[^/]+\/activity|pages\/[^/]+\/doc|bots\/local\/turns\/[^/]+\/renew)$/

/** The key of a call, or undefined when it needs none. A body with a key of its own names the act: that is the key. */
export function actKey(method: string, path: string, body: unknown): string | undefined {
  if (method !== 'POST' || OPTIONAL.test(resourceOf(path))) return undefined
  const own = (body as { idempotencyKey?: unknown } | null | undefined)?.idempotencyKey
  return typeof own === 'string' && /^[\x21-\x7e]{1,200}$/.test(own) ? own : newIdempotencyKey()
}

/** Gateway's answers about a key, in words for the person. Its own say "Idempotency-Key". */
export function unsureWords(code: string | null): string | undefined {
  if (code === 'idempotency_in_progress') return 'Nexus is still working on this. Wait a moment, then check before you try again.'
  if (code === 'idempotency_interrupted') return "Nexus didn't finish this, and part of it may be done. Check before you try again."
  if (code === 'idempotency_key_reused') return "Couldn't do that. Try again."
}
