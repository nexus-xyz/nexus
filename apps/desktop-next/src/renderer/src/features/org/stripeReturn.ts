import { useQueryClient } from '@tanstack/react-query'
import { useCallback, useEffect, useState } from 'react'
import { useWeb } from '@/features/settings'
import { kept } from '@/models/kept'
import { site } from '@/services/site'
import { forgetMark, returnMark, type Mark } from '@/services/stripeMarks'
import type { Billing } from '@shared/rest/billing'

/** What Stripe's page or the bank's can change. Usage moves by itself, so it is left out. */
const shown = (b: Billing) => JSON.stringify([b.card, b.backup, b.credits?.purchasedUsd, b.live, b.trial?.hasCard, b.pastDue, b.after?.failed, b.after?.phase])

const EVERY_MS = 5_000
/** Stripe tells Nexus a moment after its page, and a person can take a while there. */
const FOR_MS = 10 * 60_000

/** What billing showed when the person left, for this person and organization, through the reload that the way back is.
 *  A digest: nothing of the card or the money is written. */
const trips = kept<{ before: string; until: number }>('stripe-trip', { stays: true })

/** FNV-1a. It only has to tell that something changed. */
function digest(text: string) {
  let hash = 0x811c9dc5
  for (let at = 0; at < text.length; at++) hash = Math.imul(hash ^ text.charCodeAt(at), 0x01000193)
  return (hash >>> 0).toString(16)
}

export function leftForStripe(before: Billing, now = Date.now()) {
  forgetMark()
  trips.put('billing', { before: digest(shown(before)), until: now + FOR_MS })
}

/** How soon to read billing again, after a visit to Stripe or the bank. `false`: nothing is waited for. */
export function rereadMs(data: Billing | undefined, now = Date.now()): number | false {
  const trip = trips.getState().billing
  if (!trip) return false
  if (!data || (now < trip.until && digest(shown(data)) === trip.before)) return EVERY_MS
  trips.put('billing', undefined)
  return false
}

/** Longer than Stripe's notice takes. */
export const CONFIRM_MS = 60_000

/** What Billing says to a person who is back and sees no change. Nothing without a trip of theirs from this device. */
export function returnWords(mark: Mark | undefined, waiting: boolean, waited: boolean) {
  if (!waiting) return undefined
  if (mark === 'left') return 'You left Stripe before finishing.'
  return mark && waited ? 'Not confirmed yet. Check your receipts before you try again.' : undefined
}

export function useReturnNotice() {
  const waiting = trips((all) => !!all.billing)
  const back = returnMark()
  const [waited, setWaited] = useState(false)
  const since = back?.at
  useEffect(() => {
    if (since === undefined) return
    const timer = setTimeout(() => setWaited(true), Math.max(0, since + CONFIRM_MS - Date.now()))
    return () => clearTimeout(timer)
  }, [since])
  return returnWords(back?.mark, waiting, waited)
}

/**
 * Opens a page where money or the card is handled, and watches for what it changes. On the website it takes this tab, as
 * Stripe comes back to it, and a new tab after a server's answer is blocked. `beside`: a page that does not come back.
 */
export function useStripe() {
  const web = useWeb()
  const client = useQueryClient()
  return useCallback(
    (url: string, { beside = false } = {}) => {
      if (!url.startsWith('https://')) throw new Error("Couldn't open Stripe. Try again.")
      const data = client.getQueryData<Billing>(['billing'])
      if (data) leftForStripe(data)
      if (site && !beside) location.assign(url)
      else web.openUrl(url)
    },
    [web, client],
  )
}
