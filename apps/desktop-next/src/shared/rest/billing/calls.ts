import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import { MAX_LIMIT_USD } from '../billingRules'
import { bool, list, num, obj, seg, str } from '../read'
import type { Allowance, CardOnFile, LivePlan, PlanChange, ReferralMonth, Trial } from '../billing'

/** A subscription in these states is paid again at the end of its period. */
const RENEWS = ['active', 'trialing', 'past_due']
const HOLDS = ['active', 'trialing', 'past_due', 'unpaid', 'incomplete', 'paused']
function livePlan(value: unknown): LivePlan | null {
  const p = obj(value)
  if (!HOLDS.includes(str(p.status))) return null
  const pending = p.pendingChange ? obj(p.pendingChange) : null
  const ends = str(p.cancelAt) || (p.cancelAtPeriodEnd === true ? str(p.currentPeriodEnd) : '')
  const off = obj(p.discount)
  const [percentOff, amountOff] = [num(off.percentOff) ?? 0, str(off.amountOff)]
  return {
    plan: str(p.plan),
    interval: p.interval === 'year' ? 'year' : 'month',
    seats: num(p.seats) ?? 0,
    ends,
    renews: !ends && RENEWS.includes(str(p.status)) ? str(p.currentPeriodEnd) : '',
    pending: pending && str(pending.plan) ? { plan: str(pending.plan), at: str(pending.at), interval: str(pending.interval), seats: num(pending.seats) ?? 0 } : null,
    ...((percentOff > 0 || Number(amountOff) > 0) && { discount: { percentOff, amountOff, currency: str(off.currency), endsAt: str(off.endsAt) } }),
  }
}
function trialOf(value: unknown): Trial | null {
  const t = obj(value)
  if (!str(t.plan) || !Date.parse(str(t.startsAt)) || !Date.parse(str(t.endsAt))) return null
  return { plan: str(t.plan), seats: num(t.seats) ?? 0, startsAt: str(t.startsAt), endsAt: str(t.endsAt), hasCard: bool(t.hasCard), choice: str(t.choice) }
}
function allowanceOf(value: unknown): Allowance | null {
  const meter = (all: unknown, used: string, included: string) => (num(obj(all)[used]) === undefined || num(obj(all)[included]) === undefined ? null : { used: num(obj(all)[used])!, included: num(obj(all)[included])! })
  const a = obj(value)
  const both = { ai: meter(a.ai, 'usedUsd', 'includedUsd'), cloud: meter(a.cloud, 'usedHours', 'includedHours'), resetsAt: str(a.resetAt) }
  return both.ai || both.cloud ? both : null
}
function cardOf(value: unknown): CardOnFile | null {
  if (!value) return null
  const c = obj(value)
  return { brand: str(c.brand), last4: str(c.last4), expMonth: num(c.expMonth) ?? 0, expYear: num(c.expYear) ?? 0 }
}
const change = (value: unknown): PlanChange => {
  const a = obj(value)
  return { when: str(a.when), at: str(a.at), amountDueUsd: num(a.amountDueUsd) === undefined ? '' : String(a.amountDueUsd), url: str(a.url), pending: a.pending === true }
}

/** Nothing is shown unless all is there that the person must know before they give a card. */
export function monthOf(value: unknown): ReferralMonth | null {
  const m = obj(value)
  const o = obj(m.offer)
  const [state, planName, cents] = [str(m.state), str(m.planName), num(o.priceUsdCents)]
  if (!planName || (state !== 'offered' && state !== 'waits' && state !== 'running')) return null
  const offer = str(o.firstChargeAt) && cents ? { kind: o.kind === 'keep' ? ('keep' as const) : ('invitee' as const), firstChargeAt: str(o.firstChargeAt), priceUsd: cents / 100 } : null
  const month: ReferralMonth = { state, planName, offer, cardUsed: bool(m.cardUsed), startsFrom: str(m.startsFrom), endsAt: str(m.endsAt), renews: bool(m.renews) }
  const whole = { offered: offer, waits: month.startsFrom, running: month.endsAt }[state]
  return whole ? month : null
}

const money = (value: unknown) => `$${(num(value) ?? 0).toLocaleString('en-US', { maximumFractionDigits: 2 })}`
/** What a redeemed code gave, in one line. */
export function gift(answer: unknown): string {
  const a = obj(answer)
  const p = a.promo ? obj(a.promo) : null
  if (p) {
    const gave: Record<string, string> = {
      credit: `${money(p.creditUsd)} of credit added.`,
      monthly_credit: `${money(p.monthlyCreditUsd)} of credit each month. This month's is already added.`,
      plan_time: 'Free plan time added.',
      model_discount: `${num(p.percent) ?? 0}% of the spend on ${str(p.model) || 'that model'} comes back as credit.`,
      team_discount: `${num(p.percentPerTeammate) ?? 0}% off the plan for each teammate who joins.`,
      cloud_hours: `${num(p.hours) ?? 0} hours of cloud time, free.`,
      cloud_discount: `${num(p.percent) ?? 0}% off cloud use.`,
    }
    return gave[str(p.kind)] ?? 'The code is applied.'
  }
  const org = a.org ? obj(a.org) : null
  if (org) return a.created === true ? `${str(org.name)} is ready, and you own it.` : `${str(org.name)} now includes you.`
  return 'The code is redeemed.'
}

export default defineRest<'billing'>({
  'billing.summary': async (_p, rest) => {
    const a = obj(await rest.get('/v1/billing'))
    const [credits, free, topup, after, due] = [a.credits, a.freeStart, a.autoTopup, a.afterTheFact, a.pastDue].map((v) => (v ? obj(v) : null))
    return {
      // A server from before billing managers answers owners only, and says nothing.
      manages: a.canManageBilling === undefined ? 'pricing' in a : bool(a.canManageBilling),
      testMode: a.mode === 'test',
      credits: credits ? { purchasedUsd: num(credits.purchasedUsd) ?? 0, remainingUsd: num(credits.remainingUsd) ?? 0 } : null,
      promotionalUsd: num(a.promotionalCreditUsd) ?? 0,
      freeStart: free ? { grantedUsd: num(free.grantedUsd) ?? 0, remainingUsd: num(free.remainingUsd) ?? 0 } : null,
      card: cardOf(a.paymentMethod),
      ...('additionalPaymentMethod' in a && { backup: cardOf(a.additionalPaymentMethod) }),
      topup: topup ? { enabled: bool(topup.enabled), belowUsd: num(topup.belowUsd) ?? 0, addUsd: num(topup.addUsd) ?? 0, offReason: topup.enabled === true ? '' : str(topup.offReason) } : null,
      after: after
        ? {
            enabled: bool(after.enabled),
            limitUsd: num(after.limitUsd) ?? 0,
            monthSpentUsd: num(after.monthSpentUsd) ?? 0,
            phase: str(after.phase),
            failed: after.failed ? str(obj(after.failed).reason) || 'payment_failed' : '',
            pending: bool(after.pending),
            unpaidUsd: num(after.unpaidUsd) ?? num(after.owedUsd) ?? 0,
            chargeUsd: num(after.chargeUsd) ?? 0,
            thresholdUsd: num(after.thresholdUsd) ?? num(obj(a.pricing).thresholdUsd) ?? 0,
            leftUsd: num(after.leftUsd) ?? Math.max(0, (num(after.limitUsd) ?? 0) - (num(after.monthSpentUsd) ?? 0)),
            refusedUsd: num(after.refusedUsd) ?? null,
          }
        : null,
      trial: trialOf(a.trial),
      allowance: allowanceOf(a.planAllowance),
      plan: str(obj(a.plan).plan) || str(a.plan),
      live: livePlan(a.plan),
      ...(a.planSettlementPending === true ? { planHold: 'settling' as const } : !!a.planManagementError && { planHold: 'unavailable' as const }),
      ...(a.billingProvider === 'autumn' ? { cancels: 'personal' as const } : a.planCancelable === true && { cancels: 'company' as const }),
      pricing: { minPurchaseUsd: num(obj(a.pricing).minPurchaseUsd) ?? 10, maxLimitUsd: num(obj(a.pricing).maxLimitUsd) ?? MAX_LIMIT_USD, minFinalUsd: num(obj(a.pricing).minFinalChargeUsd) ?? 0.5, ...(num(obj(a.pricing).markupBps) !== undefined && { markupPercent: num(obj(a.pricing).markupBps)! / 100 }) },
      pastDue: due ? { period: str(due.period), blockedFrom: str(due.blockedFrom), invoiceUrl: str(due.invoiceUrl) } : null,
      pricingChange: str(obj(a.pricingChange).effectiveOn),
    }
  },
  'billing.month': (_p, rest) =>
    rest.get('/v1/billing/referral-month').then(monthOf, (error: unknown) => {
      // An older server, or one that takes no payments.
      if (error instanceof GatewayError && (error.status === 404 || error.status === 503)) return null
      throw error
    }),
  'billing.startMonth': async (_p, rest) => ({ url: str(obj(await rest.post('/v1/billing/referral-month', {})).url) }),
  'billing.receipts': async (_p, rest) =>
    list(await rest.get('/v1/billing/receipts'), 'receipts', 'data').map((r) => ({
      id: str(r.id),
      at: str(r.createdAt) || str(r.at),
      what: str(r.description) || str(r.kind),
      amountUsd: num(r.amountUsd) ?? 0,
      status: str(r.status),
      url: str(r.url),
      receipt: r.receipt === true,
    })),
  'billing.buyCredits': async ({ amountUsd, key }, rest) => {
    const a = obj(await rest.post('/v1/billing/credits', { amountUsd }, { 'idempotency-key': key }))
    return { status: str(a.status), url: str(a.url) }
  },
  'billing.setTopup': async (body, rest) => void (await rest.put('/v1/billing/auto-topup', body)),
  'billing.setAfterTheFact': async (body, rest) => void (await rest.put('/v1/billing/after-the-fact', body)),
  'billing.portal': async (_p, rest) => ({ url: str(obj(await rest.post('/v1/billing/portal', {})).url) }),
  'billing.cardPage': async ({ another }, rest) => ({ url: str(obj(await rest.post('/v1/billing/payment-method', another ? { role: 'additional' } : {})).url) }),
  'billing.promoteBackup': async (_p, rest) => void (await rest.post('/v1/billing/payment-method/additional/promote', {})),
  'billing.removeBackup': async (_p, rest) => void (await rest.delete('/v1/billing/payment-method/additional')),
  'billing.confirmPayment': async (_p, rest) => ({ url: str(obj(await rest.post('/v1/billing/confirm-payment', {})).url) }),
  'billing.choosePlan': async ({ plan }, rest) => ({ url: str(obj(obj(await rest.post('/v1/billing/trial/choice', { plan })).checkout).url) }),
  'billing.redeem': async ({ code }, rest) => ({ message: gift(await rest.post('/v1/partner-codes/redeem', { code })) }),
  'billing.receipt': async ({ id }, rest) => ({ url: str(obj(await rest.get(`/v1/billing/receipts/${seg(id)}`)).url) }),
  'billing.plans': async (_p, rest) =>
    list(obj(await rest.get('/v1/billing/plans')).plans).map((p) => ({
      key: str(p.plan),
      name: str(p.name) || str(p.plan),
      perSeat: p.perSeat === true,
      minSeats: num(p.minSeats) ?? 1,
      includedHours: num(p.includedHours) ?? 0,
      prices: list(p.intervals).map((i) => ({ interval: i.interval === 'year' ? ('year' as const) : ('month' as const), amountUsd: str(i.amountUsd) || String(num(i.amountUsd) ?? ''), includedUsd: str(i.includedUsd) || String(num(i.includedUsd) ?? 0) })),
    })),
  'billing.startPlan': async (body, rest) => ({ url: str(obj(await rest.post('/v1/billing/plan', body)).url) }),
  'billing.changePlan': async (body, rest) => change(await rest.post('/v1/billing/plan/change', body)),
  'billing.keepPlan': async (_p, rest) => void (await rest.delete('/v1/billing/plan/change')),
  'billing.seats': async (_p, rest) => {
    const a = obj(await rest.get('/v1/orgs/seats'))
    const limit = num(a.limit) ?? null
    const assigned = num(a.assigned) ?? 0
    return {
      limit,
      source: str(a.source),
      assigned,
      free: num(a.free) ?? Math.max(0, (limit ?? 0) - assigned),
      max: num(a.max) ?? 1000,
      members: list(a.members).map((m) => ({ userId: str(m.userId), name: str(m.name) || str(m.email) || 'Someone', holdsSeat: m.holdsSeat === true })),
    }
  },
  'billing.buySeats': async (body, rest) => change(await rest.post('/v1/billing/seats', body)),
  'billing.setSeat': async ({ userId, holds }, rest) => void (holds ? await rest.put(`/v1/orgs/seats/${seg(userId)}`, {}) : await rest.delete(`/v1/orgs/seats/${seg(userId)}`)),
})
