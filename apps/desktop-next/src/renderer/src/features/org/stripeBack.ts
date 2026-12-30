// How Stripe or the bank sent the person back to Billing: `?checkout=credits&session_id=…`, `?confirmed=1&redirect_status=…`.
// Also the links that open one row: `?topup=1`, `?buy=credits`, `?card=1`.

export interface Back {
  /** The row to show. */
  row?: string
  said?: string
  /** The bank said no. */
  bad?: true
  /** Something is on its way from Stripe: billing is read again until it shows. */
  waits?: true
}

const RETURNS: Record<string, Back> = {
  done: { said: 'Back from Stripe. The card shows here once Stripe confirms it, within a minute.', row: 'payment', waits: true },
  cancelled: { said: 'You left without saving a card. Nothing changed.', row: 'payment' },
  credits: { said: 'Back from Stripe. The credits show here once Stripe confirms the payment, within a minute.', row: 'balance', waits: true },
  credits_cancelled: { said: 'You left without paying. Nothing was charged.', row: 'balance' },
  plan: { said: 'Back from Stripe. The plan shows here once Stripe confirms the payment, within a minute.', row: 'plan', waits: true },
  plan_cancelled: { said: 'You left without paying. Your plan stays as it was.', row: 'plan' },
}

/** What the address asks of Billing. Undefined: nothing. */
export function backOf(of: Record<string, string | undefined>): Back | undefined {
  if (of.confirmed === '1') {
    // Stripe's word for the bank's check. It leaves it out when there was none to do.
    const passed = !of.redirect_status || of.redirect_status === 'succeeded' || of.redirect_status === 'processing'
    return passed
      ? { said: "Your bank's check is done. The payment shows here once Stripe confirms it, within a minute.", waits: true }
      : { said: "Your bank didn't confirm the payment. Nothing was charged. Confirm it again, or change the card.", bad: true }
  }
  if (of.checkout) return Object.hasOwn(RETURNS, of.checkout) ? RETURNS[of.checkout] : {}
  if (of.topup === '1' || of.buy === 'credits') return { row: 'buy' }
  if (of.card === '1') return { row: 'payment' }
  // What Stripe adds to an address says who paid: it never stays there.
  return Object.keys(of).some((name) => name === 'session_id' || name.startsWith('payment_intent')) ? {} : undefined
}
