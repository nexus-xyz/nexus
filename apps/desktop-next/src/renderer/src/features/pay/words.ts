import type { BillingBlock } from '@shared/rest/pay'

// What the composer says about paying, before a send is refused: the desktop app's words
// (nexus-desktop-setup/src/pay_notice.rs). It never blocks sending, since a call on the person's own key still runs.

export type PayNotice =
  /** Nexus cannot pay the next call. */
  | { kind: 'refused'; title: string; body: string; action: string; block: BillingBlock }
  /** The free start or this month's limit is near its end. */
  | { kind: 'line'; text: string; share?: number }

const DAY = 86_400_000
/** One short line in a pill: the title says what stopped and the button what to do, so only what they leave out is here. */
const KEEPS = 'Your own keys still work.'

type Json = Record<string, unknown>
const obj = (value: unknown): Json => (value && typeof value === 'object' ? (value as Json) : {})
const text = (value: unknown) => (typeof value === 'string' ? value : undefined)
const usd = (value: unknown) => (typeof value === 'string' && /^\d+(\.\d{0,6})?$/.test(value.trim()) ? Math.round(Number(value) * 1e6) : undefined)
const dollars = (micros: number) => {
  const cents = Math.round(micros / 10_000)
  return cents % 100 === 0 ? `$${cents / 100}` : `$${(cents / 100).toFixed(2)}`
}
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
/** A time that decides something: "1 Dec, 00:00 UTC". */
function day(at: string | undefined) {
  const date = new Date(at ?? '')
  if (Number.isNaN(date.getTime())) return undefined
  const two = (n: number) => String(n).padStart(2, '0')
  return `${date.getUTCDate()} ${MONTHS[date.getUTCMonth()]}, ${two(date.getUTCHours())}:${two(date.getUTCMinutes())} UTC`
}

export function payNotice(spend: Json, now: number): PayNotice | undefined {
  const pays = spend.nexusPays ? obj(spend.nexusPays) : undefined
  if (!pays) return
  const subsidy = obj(spend.subsidy)
  const grant = usd(subsidy.grantedUsdDecimal) || undefined
  const changes = text(pays.changesAt)
  if (pays.pays === false) return text(pays.reason) ? refused(text(pays.reason)!, grant, changes) : undefined
  if (pays.payer === 'card') {
    const used = typeof pays.limitUsedPercent === 'number' ? pays.limitUsedPercent : 0
    const at = new Date(now)
    const resets = day(new Date(Date.UTC(at.getUTCFullYear(), at.getUTCMonth() + 1, 1)).toISOString())
    return used >= 80 ? { kind: 'line', text: `Usage limit · ${used}% used · resets on ${resets}`, share: Math.min(used, 100) } : undefined
  }
  if (pays.payer !== 'free_start' || !grant) return
  const left = Math.min(Math.max(usd(subsidy.remainingUsdDecimal) ?? 0, 0), grant)
  const used = grant - left
  const parts = [`Free ${dollars(grant)}`]
  let share: number | undefined
  if (used * 5 >= grant * 4) parts.push(`${(share = Math.floor((used * 100) / grant))}% used`)
  const ends = Date.parse(changes ?? '')
  if (!Number.isNaN(ends) && ends - now <= 7 * DAY) {
    const days = Math.ceil(Math.max(ends - now, 0) / DAY)
    parts.push(days === 0 ? 'expires today' : days === 1 ? 'expires in 1 day' : `expires in ${days} days`)
  }
  return parts.length > 1 ? { kind: 'line', text: parts.join(' · '), share } : undefined
}

function refused(reason: string, grant: number | undefined, changes: string | undefined): PayNotice {
  const free = grant ? `free ${dollars(grant)}` : 'free credit'
  const say = (title: string, body: string, action: string, block: BillingBlock): PayNotice => ({ kind: 'refused', title, body, action, block })
  switch (reason) {
    case 'free_start_used_up':
      return say(`Your ${free} is used up`, KEEPS, 'Set up billing', 'free_start_used')
    case 'free_start_expired':
      return say(`Your ${free} expired`, KEEPS, 'Set up billing', 'free_start_used')
    case 'credits_out':
      return say('Your Nexus credits are used up', KEEPS, 'Buy credits', 'credits_out')
    case 'usage_limit_reached': {
      const until = day(changes)
      return say("This month's usage limit is used up", until ? `Resets ${until}.` : KEEPS, 'Change limit', 'usage_limit')
    }
    case 'charge_failed':
      return say("A payment didn't go through", KEEPS, 'Fix payment', 'payment_failed')
    case 'card_needs_confirming':
      return say('The bank wants you to confirm a payment', 'Nothing is charged until then.', 'Confirm payment', 'payment_failed')
    case 'card_disputed':
      return say('A payment on the card was disputed', KEEPS, 'Add another card', 'payment_failed')
    case 'past_due':
      return say('A payment is past due', KEEPS, 'Pay invoice', 'past_due')
    case 'billing_off':
      return say("Pay as you go isn't set up", KEEPS, 'Set up billing', 'billing')
    case 'charge_processing':
      return say('A payment is still going through', 'A bank payment can take a few days.', 'Buy credits', 'credits_out')
    default:
      return say("Model calls can't be billed right now", KEEPS, 'Open billing', 'billing')
  }
}
