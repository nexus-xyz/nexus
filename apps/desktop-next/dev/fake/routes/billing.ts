import { limitProblem, purchaseProblem, topupProblem } from '../../../src/shared/rest/billingRules'
import { part, Refused, type Routes } from '../routes'
import type { World } from '../world'
import { here } from './account'

const make = () => ({
  canManageBilling: true,
  mode: 'test',
  planCancelable: true as boolean,
  plan: { plan: 'teams_pro_v4', status: 'active', interval: 'month', seats: 3, currentPeriodEnd: '2027-01-01T00:00:00Z', cancelAtPeriodEnd: false, pendingChange: null as object | null } as { plan: string; status: string; interval: string; seats: number; currentPeriodEnd: string; cancelAtPeriodEnd: boolean; pendingChange: object | null } | null,
  pricing: { markupBps: 500, thresholdUsd: '50.00', minPurchaseUsd: '10.00', defaultLimitUsd: '200.00', maxLimitUsd: '100000' },
  credits: { purchasedUsd: '50.000000', remainingUsd: '18.400000' },
  promotionalCreditUsd: '5.000000',
  paymentMethod: { brand: 'visa', last4: '4242', expMonth: 8, expYear: 2028 },
  additionalPaymentMethod: null as object | null,
  autoTopup: { enabled: false, belowUsd: '10.00', addUsd: '25.00' },
  afterTheFact: { enabled: false, limitUsd: '200.00', monthSpentUsd: '0.00' },
})

const plan = (key: string, name: string, month: string, year: string) => ({
  plan: key,
  name,
  perSeat: true,
  minSeats: 1,
  includedHours: 40,
  intervals: [
    { interval: 'month', amountUsd: month, includedUsd: '20.00' },
    { interval: 'year', amountUsd: year, includedUsd: '20.00' },
  ],
})
const ask = (body: unknown) => {
  const b = body as { plan: string; interval: string; seats?: number; dryRun?: boolean }
  if (!b.plan || (b.interval !== 'month' && b.interval !== 'year') || !b.seats) throw new Refused(400, 'invalid_request', 'plan, interval and seats are required.')
  return b
}
const seats = () => ({
  limit: 3,
  members: [
    { userId: 'u_sam', email: 'sam@example.com', name: 'Sam Example', holdsSeat: true },
    { userId: 'u_ana', email: 'ana@example.com', name: 'Ana Lima', holdsSeat: true },
    { userId: 'u_kim', email: 'kim@example.com', name: 'Kim Park', holdsSeat: false },
  ],
})

/** A world's own billing without credits has no payments either. A saved change must not take the receipts away. */
const billed = (world: World) => world.rest?.billing as { credits?: object } | undefined

export default {
  // `rest.billing`: what is not as usual, such as a charge that failed.
  'GET /v1/billing': ({ world }) => {
    if ((world.rest?.billing as { off?: true } | undefined)?.off) throw new Refused(503, 'not_configured', 'Stripe needs a key on this server.')
    const all = part(world, 'billing', () => ({ ...make(), ...(world.rest?.billing as object) })) as ReturnType<typeof make> & { trial?: object; planAllowance?: object }
    // Who may not change billing reads only the free period, and nothing when there is none.
    if ((world.rest?.org as { id?: string } | undefined)?.id === 'org_beta' || (world.rest?.admin as { bills: boolean } | undefined)?.bills === false) {
      if (!all.trial) throw new Refused(403, 'role_required', "Only an owner can see the organization's billing.")
      return { mode: all.mode, trial: all.trial, planAllowance: all.planAllowance }
    }
    return all
  },
  // `rest.month`: a friend's free month. The usual server gives none. `later`: Stripe tells Nexus a moment after its page.
  'GET /v1/billing/referral-month': ({ world }) => {
    if (!world.rest?.month) throw new Refused(503, 'not_configured', 'Plans are not configured on this server.')
    // As Gateway answers: only the person's own space has one.
    if (here(world).id !== 'org_sam') return { ...(world.rest.month as object), state: 'none', offer: null }
    return world.rest.month
  },
  'POST /v1/billing/referral-month': ({ world }) => {
    const month = world.rest?.month as { state?: string; next?: object } | undefined
    if (month?.state !== 'offered') throw new Refused(409, 'no_referral_month', 'There is no free month to start.')
    setTimeout(() => {
      Object.assign(part(world, 'billing', make), month.next && { plan: { plan: 'plus', status: 'trialing', interval: 'month', seats: 1, currentPeriodEnd: '2027-01-31T10:00:00Z', cancelAtPeriodEnd: false, pendingChange: null }, paymentMethod: { brand: 'visa', last4: '4242', expMonth: 8, expYear: 2028 } })
      Object.assign(month, month.next)
    }, 1500)
    return { url: 'https://checkout.stripe.example/c/month' }
  },
  'GET /v1/billing/receipts': ({ world }) => billed(world) && !billed(world)!.credits ? { receipts: [] } : ({ receipts: [{ id: 'pi_1', at: '2026-12-02T10:00:00Z', kind: 'credits', description: 'Credits', amountUsd: '50.000000', status: 'paid', url: null, receipt: true }] }),
  'GET /v1/billing/receipts/:id': () => ({ url: 'https://pay.stripe.example/r/1' }),
  'GET /v1/billing/plans': ({ world }) => ({ audience: 'company', plans: world.rest?.month ? [{ ...plan('plus', 'Plus', '20.00', '200.00'), perSeat: false }] : [...((world.rest?.billing as { trial?: object } | undefined)?.trial ? [plan('teams_plus', 'Teams Plus', '5.00', '50.00'), plan('teams_pro', 'Teams Pro', '25.00', '250.00')] : [plan('teams_pro_v4', 'Teams Pro', '25.00', '250.00'), plan('teams_max_v4', 'Teams Max', '100.00', '1000.00')])] }),
  'POST /v1/billing/plan': ({ world, body }) => {
    ask(body)
    if (part(world, 'billing', make).plan) throw new Refused(409, 'plan_exists', 'This organization already has a plan.')
    return { url: 'https://checkout.stripe.example/c/1' }
  },
  'POST /v1/billing/plan/change': ({ world, body }) => {
    const free = body as { plan: string; seats?: number; dryRun?: boolean }
    if (free.plan === 'free') {
      // A personal plan refuses `seats`, so none are sent.
      if (free.seats !== undefined || typeof free.dryRun !== 'boolean') throw new Refused(400, 'invalid_request', 'dryRun is required, and Free has no seats.')
      const at = '2027-01-01T00:00:00Z'
      if (!free.dryRun) Object.assign(part(world, 'billing', make).plan!, { cancelAtPeriodEnd: true, currentPeriodEnd: at })
      return { when: 'period_end', at }
    }
    const b = ask(body)
    if (typeof b.dryRun !== 'boolean') throw new Refused(400, 'invalid_request', 'dryRun is required.')
    const billing = part(world, 'billing', make)
    const up = b.plan === 'teams_max_v4'
    if (!b.dryRun) Object.assign(billing.plan!, up ? { plan: b.plan, interval: b.interval } : { pendingChange: { plan: b.plan, interval: b.interval, seats: b.seats, at: '2027-01-01T00:00:00Z' } })
    return up ? { when: 'now', amountDueUsd: '412.50' } : { when: 'period_end', at: '2027-01-01T00:00:00Z' }
  },
  'DELETE /v1/billing/plan/change': ({ world }) => {
    const plan = part(world, 'billing', make).plan
    if (!plan || (!plan.cancelAtPeriodEnd && !plan.pendingChange)) throw new Refused(409, 'no_pending_change', 'No change is scheduled.')
    Object.assign(plan, { cancelAtPeriodEnd: false, pendingChange: null })
    return { plan }
  },
  'POST /v1/billing/seats': ({ world, body }) => {
    const { seats: n, dryRun } = body as { seats: number; dryRun: boolean }
    if (!Number.isInteger(n) || n < 1 || n > 1000 || typeof dryRun !== 'boolean') throw new Refused(400, 'invalid_request', 'seats is a whole number from 1 to 1000.')
    const s = part(world, 'seats', seats)
    const up = n > s.limit
    if (!dryRun && up) {
      s.limit = n
      part(world, 'billing', make).plan!.seats = n
    }
    return up ? { when: 'now', amountDueUsd: '50.00' } : { when: 'period_end', at: '2027-01-01T00:00:00Z' }
  },
  'GET /v1/orgs/seats': ({ world }) => {
    const s = part(world, 'seats', seats)
    const assigned = s.members.filter((m) => m.holdsSeat).length
    return { ...s, assigned, free: s.limit - assigned, source: 'stripe', max: 1000, canBuy: true }
  },
  'PUT /v1/orgs/seats/:userId': ({ world, params }) => {
    const s = part(world, 'seats', seats)
    if (s.members.filter((m) => m.holdsSeat).length >= s.limit) throw new Refused(409, 'no_free_seat', 'No seat is free.')
    s.members.find((m) => m.userId === params.userId)!.holdsSeat = true
  },
  'DELETE /v1/orgs/seats/:userId': ({ world, params }) => void (part(world, 'seats', seats).members.find((m) => m.userId === params.userId)!.holdsSeat = false),
  'POST /v1/billing/credits': ({ world, body }) => {
    const { amountUsd } = body as { amountUsd: string }
    if (typeof amountUsd !== 'string' || (Number(amountUsd) < 10)) throw new Refused(400, 'invalid_amount', purchaseProblem(String(amountUsd), 10) || 'amountUsd is a string.')
    const usd = Number(amountUsd)
    // The way to see a purchase that got no answer.
    if (usd === 999) throw new Refused(504, 'timeout', "Nexus didn't answer in time. Try again.")
    if (usd > 1000) throw new Refused(402, 'card_declined', "The purchase didn't go through. Nothing was charged.")
    const credits = part(world, 'billing', make).credits
    credits.purchasedUsd = String(Number(credits.purchasedUsd) + usd)
    credits.remainingUsd = String(Number(credits.remainingUsd) + usd)
    return { status: 'credited', amountUsd }
  },
  'PUT /v1/billing/auto-topup': ({ world, body }) => {
    const { enabled, belowUsd, addUsd } = body as { enabled: boolean; belowUsd?: string; addUsd?: string }
    const problem = enabled ? topupProblem(String(belowUsd), String(addUsd), 10) : ''
    if (typeof enabled !== 'boolean' || problem) throw new Refused(400, 'invalid_request', problem || 'enabled is required.')
    Object.assign(part(world, 'billing', make).autoTopup, body as object)
  },
  'PUT /v1/billing/after-the-fact': ({ world, body }) => {
    const { enabled, limitUsd } = body as { enabled: boolean; limitUsd?: string }
    const problem = limitUsd === undefined ? '' : limitProblem(limitUsd)
    if (typeof enabled !== 'boolean' || problem) throw new Refused(400, 'invalid_request', problem || 'enabled is required.')
    Object.assign(part(world, 'billing', make).afterTheFact, body as object)
  },
  'POST /v1/billing/payment-method': ({ world, body }) => {
    // `stripeLater`: the person saves a new card on Stripe's page a moment later, and Stripe tells Nexus.
    if ((world.rest?.billing as { stripeLater?: true } | undefined)?.stripeLater) {
      const billing = part(world, 'billing', make)
      setTimeout(() => (billing.paymentMethod = { brand: 'mastercard', last4: '4444', expMonth: 8, expYear: 2030 }), 3000)
    }
    return { url: `https://checkout.stripe.example/${(body as { role?: string } | undefined)?.role ?? 'primary'}`, expiresAt: '2027-01-01T00:00:00Z' }
  },
  'POST /v1/billing/payment-method/additional/promote': ({ world }) => {
    const billing = part(world, 'billing', make) as unknown as Record<string, unknown>
    if (!billing.additionalPaymentMethod) throw new Refused(409, 'no_additional_payment_method', 'No backup card is on file.')
    ;[billing.paymentMethod, billing.additionalPaymentMethod] = [billing.additionalPaymentMethod, billing.paymentMethod]
    return { paymentMethod: billing.paymentMethod }
  },
  'DELETE /v1/billing/payment-method/additional': ({ world }) => void (part(world, 'billing', make).additionalPaymentMethod = null),
  'POST /v1/billing/confirm-payment': () => ({ status: 'redirect', url: 'https://bank.example/confirm' }),
  'POST /v1/billing/trial/choice': ({ world, body }) => {
    const { plan: choice } = body as { plan: string }
    if (!['teams_plus', 'teams_pro', 'free'].includes(choice)) throw new Refused(400, 'invalid_choice', 'Choose teams_plus, teams_pro or free.')
    const billing = part(world, 'billing', make) as unknown as { trial?: { choice: string | null; hasCard: boolean } }
    if (!billing.trial) throw new Refused(409, 'no_free_period', 'No free period runs.')
    billing.trial.choice = choice
    return { trial: billing.trial, checkout: choice === 'free' || billing.trial.hasCard ? null : { url: 'https://checkout.stripe.example/setup' } }
  },
  'POST /v1/billing/portal': () => ({ url: 'https://billing.stripe.example/portal' }),
  'POST /v1/partner-codes/redeem': ({ body }) => {
    if ((body as { code: string }).code !== 'SPRING20') throw new Refused(404, 'unknown_code', "That code didn't work.")
    return { promo: { kind: 'credit', creditUsd: '20.00', label: 'Spring' } }
  },
} satisfies Routes
