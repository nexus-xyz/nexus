import { kept } from '@/models/kept'
import { samePerson } from '@/models/scope'
import { newKey } from '@/services/core'
import { call } from '@/services/platform'

// A purchase of credits that got no answer may have charged the card. Its key stays on this device, for this person and
// organization, through a reload and a quit, until the answer is known: Gateway does not charge twice for one key.

export interface Unanswered {
  key: string
  amountUsd: string
  /** When it was first sent. */
  at: number
}

/** Gateway keeps the answer to a key for a day from when it first sees it. An hour less, for the clocks. */
const REMEMBERED = 23 * 3_600_000

const purchases = kept<Unanswered>('purchase', { stays: true })
export const useUnanswered = () => purchases((all) => all.credits)
/** Whether the same purchase can still be sent. After that, only the receipts can say what came of it. */
export const canRepeat = ({ at }: Unanswered, now = Date.now()) => now >= at && now - at < REMEMBERED
/** The person looked at their receipts: the next purchase is a new one. */
export const checkedReceipts = () => purchases.put('credits', undefined)

/** Whether this answer says that no charge was made for the key. */
function refused(status: number | undefined, again: boolean) {
  if (status === undefined || status < 400 || status >= 500) return false
  // The key is busy, was cut off, or names something else: an earlier send may have charged.
  if (status === 408 || status === 409 || status === 422) return false
  // These can turn a repeat away before its key is looked at, so they say nothing of the first send.
  return !(again && (status === 401 || status === 403 || status === 429))
}

/** Buys credits. After no answer, the same amount goes with the same key, and no other amount goes. */
export async function buyCredits(amountUsd: string) {
  const same = samePerson()
  const was = purchases.getState().credits
  if (was && (was.amountUsd !== amountUsd || !canRepeat(was))) throw new Error('Check your receipts before you buy again.')
  const sent = was ?? { key: newKey(), amountUsd, at: Date.now() }
  purchases.put('credits', sent)
  // What this device keeps is the open person's: an answer that comes after a switch leaves the key where it is.
  const over = () => {
    if (same() && purchases.getState().credits?.key === sent.key) purchases.put('credits', undefined)
  }
  try {
    const answer = await call('billing.buyCredits', { amountUsd, key: sent.key })
    over()
    return answer
  } catch (error) {
    if (refused((error as { status?: number }).status, !!was)) over()
    throw error
  }
}
