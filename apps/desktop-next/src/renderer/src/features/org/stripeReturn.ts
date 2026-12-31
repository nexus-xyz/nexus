import { useQueryClient } from '@tanstack/react-query'
import { useCallback } from 'react'
import { useWeb } from '@/features/settings'
import { samePerson } from '@/models/scope'
import { site } from '@/services/site'
import type { Billing } from '@shared/rest/billing'

/** What Stripe's page or the bank's can change. Usage moves by itself, so it is left out. */
const shown = (b: Billing) => JSON.stringify([b.card, b.backup, b.credits?.purchasedUsd, b.live, b.trial?.hasCard, b.pastDue, b.after?.failed, b.after?.phase])

const EVERY_MS = 5_000
/** Stripe tells Nexus a moment after its page, and a person can take a while there. */
const FOR_MS = 10 * 60_000
const BACK_MS = 60_000

let left: { /** Undefined: as the first answer says it. */ before?: string; until: number; same: () => boolean } | null = null

export function leftForStripe(before: Billing, now = Date.now()) {
  left = { before: shown(before), until: now + FOR_MS, same: samePerson() }
}

/** Stripe or the bank sent the person here just now: what they did there may show in a moment. */
export function backFromStripe(now = Date.now()) {
  left = { until: now + BACK_MS, same: samePerson() }
}

/** How soon to read billing again, after a visit to Stripe or the bank. `false`: nothing is waited for. */
export function rereadMs(data: Billing | undefined, now = Date.now()): number | false {
  if (!left) return false
  if (data) left.before ??= shown(data)
  if (!data || (left.same() && now < left.until && shown(data) === left.before)) return EVERY_MS
  left = null
  return false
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
