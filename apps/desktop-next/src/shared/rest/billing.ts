import { defineLater } from './api'

/** Pay as you go, with where its charge is. */
export interface AfterTheFact {
  enabled: boolean
  limitUsd: number
  monthSpentUsd: number
  /** `failed`, `needs_confirmation`, …. Empty from an older Gateway. */
  phase: string
  /** Why the last charge failed. Empty: it didn't. */
  failed: string
  pending: boolean
  /** Used and not paid yet, a running charge included. */
  unpaidUsd: number
  chargeUsd: number
  /** The unpaid usage that starts a charge. */
  thresholdUsd: number
  /** Of the month's limit. */
  leftUsd: number
  /** The last call that was refused because it might cost more than what is left. */
  refusedUsd: number | null
}
/** A free period from a partner code. */
export interface Trial {
  plan: string
  seats: number
  startsAt: string
  endsAt: string
  hasCard: boolean
  /** The plan after it: a plan's key, `free`, or empty. */
  choice: string
}
/** What the plan includes this month, over all seats. */
export interface Allowance {
  ai: { used: number; included: number } | null
  cloud: { used: number; included: number } | null
  /** When it starts again. */
  resetsAt?: string
}
export interface CardOnFile {
  brand: string
  last4: string
  /** 0: not told. */
  expMonth: number
  expYear: number
}
export interface Billing {
  /** The person may change billing. False: this is only the free period, which each member may read. */
  manages: boolean
  testMode: boolean
  /** Why the plan can't be changed now: Stripe's answer is still on its way, or plan controls are down. */
  planHold?: 'settling' | 'unavailable'
  credits: { purchasedUsd: number; remainingUsd: number } | null
  promotionalUsd: number
  /** What a new organization starts with. */
  freeStart: { grantedUsd: number; remainingUsd: number } | null
  card: CardOnFile | null
  /** Tried when the card is declined. Undefined: this Gateway keeps none. */
  backup?: CardOnFile | null
  /** `offReason`: why Nexus turned it off. Empty: it is on, or a person turned it off. */
  topup: { enabled: boolean; belowUsd: number; addUsd: number; offReason: string } | null
  after: AfterTheFact | null
  trial: Trial | null
  allowance: Allowance | null
  plan: string
  live: LivePlan | null
  /** Who can cancel the plan here: a company's Stripe plan, or a personal plan. Undefined: nobody, as under contract. */
  cancels?: 'company' | 'personal'
  pricing: { minPurchaseUsd: number; maxLimitUsd: number; minFinalUsd: number; /** Over the provider's price, on AI that Nexus runs. Undefined from an older Gateway. */ markupPercent?: number }
  pastDue: { period: string; blockedFrom: string; invoiceUrl: string } | null
  /** The day pricing and the Customer Terms change (`YYYY-MM-DD`). Sent until a while after it. */
  pricingChange?: string
}
export interface Receipt {
  id: string
  at: string
  what: string
  amountUsd: number
  status: string
  url: string
  /** Stripe has a receipt for it, asked for when it is opened. */
  receipt: boolean
}
export interface Plan {
  key: string
  name: string
  perSeat: boolean
  minSeats: number
  includedHours: number
  prices: { interval: 'month' | 'year'; amountUsd: string; includedUsd: string }[]
}
/** The plan a subscription holds. */
export interface LivePlan {
  plan: string
  interval: 'month' | 'year'
  seats: number
  /** When a cancelled plan ends; it does not change until it is renewed. */
  ends: string
  /** When it renews and is paid again. Empty: it does not, or Gateway doesn't say. */
  renews: string
  pending: { plan: string; at: string; interval: string; seats: number } | null
  /** From a code or a team discount. `endsAt` empty: it has no end. */
  discount?: { percentOff: number; amountOff: string; currency: string; endsAt: string }
}
/** What a change charges and when it applies; `url` is the bank's page, `pending` Stripe still settling. */
export interface PlanChange {
  when: string
  at: string
  amountDueUsd: string
  url: string
  pending: boolean
}
export interface Seats {
  /** null: the seats follow the members, and there is nothing to show. */
  limit: number | null
  source: string
  assigned: number
  free: number
  max: number
  members: { userId: string; name: string; holdsSeat: boolean }[]
}
/** The free month of an invitation, or of a friend who paid. */
export interface ReferralMonth {
  /** `offered`: it can start now. `waits`: from `startsFrom`. `running`: until `endsAt`. */
  state: 'offered' | 'waits' | 'running'
  planName: string
  /** `keep`: the month runs, and the plan can go on after it. */
  offer: { kind: 'invitee' | 'keep'; firstChargeAt: string; priceUsd: number } | null
  /** The last card they tried had a free month before. */
  cardUsed: boolean
  startsFrom: string
  endsAt: string
  renews: boolean
}
export interface PlanAsk {
  plan: string
  interval: 'month' | 'year'
  seats?: number
}

declare module './api' {
  interface RestApi {
    'billing.summary': { params: void; result: Billing }
    /** Null: there is nothing to say of one. */
    'billing.month': { params: void; result: ReferralMonth | null }
    /** Stripe's page that takes the card and starts the month. */
    'billing.startMonth': { params: void; result: { url: string } }
    'billing.receipts': { params: void; result: Receipt[] }
    /** `url`: the bank's page to approve the payment on. `key`: the same purchase sent again has the same one. */
    'billing.buyCredits': { params: { amountUsd: string; key: string }; result: { status: string; url: string } }
    'billing.setTopup': { params: { enabled: boolean; belowUsd?: string; addUsd?: string }; result: void }
    'billing.setAfterTheFact': { params: { enabled: boolean; limitUsd?: string }; result: void }
    /** Stripe's page for the card and the company's details. */
    'billing.portal': { params: void; result: { url: string } }
    /** Stripe's page that saves a card; `another` keeps the one on file. */
    'billing.cardPage': { params: { another?: boolean }; result: { url: string } }
    /** The backup card and the card change places. */
    'billing.promoteBackup': { params: void; result: void }
    'billing.removeBackup': { params: void; result: void }
    /** The same charge again, which the bank's page (`url`) approves. */
    'billing.confirmPayment': { params: void; result: { url: string } }
    /** The plan after the free period. `url`: Stripe's page for a card, when none is on file. */
    'billing.choosePlan': { params: { plan: string }; result: { url: string } }
    'billing.redeem': { params: { code: string }; result: { message: string } }
    'billing.receipt': { params: { id: string }; result: { url: string } }
    'billing.plans': { params: void; result: Plan[] }
    /** Stripe's checkout page: nothing is charged until the person pays there. */
    'billing.startPlan': { params: PlanAsk; result: { url: string } }
    'billing.changePlan': { params: PlanAsk & { dryRun: boolean }; result: PlanChange }
    /** Undoes a cancel or a change that waits for the period's end. Nothing is charged. */
    'billing.keepPlan': { params: void; result: void }
    'billing.seats': { params: void; result: Seats }
    'billing.buySeats': { params: { seats: number; dryRun: boolean }; result: PlanChange }
    'billing.setSeat': { params: { userId: string; holds: boolean }; result: void }
  }
}

export default defineLater<'billing'>(
  { 'billing.summary': true, 'billing.month': true, 'billing.startMonth': true, 'billing.receipts': true, 'billing.buyCredits': true, 'billing.setTopup': true, 'billing.setAfterTheFact': true, 'billing.portal': true, 'billing.cardPage': true, 'billing.promoteBackup': true, 'billing.removeBackup': true, 'billing.confirmPayment': true, 'billing.choosePlan': true, 'billing.redeem': true, 'billing.receipt': true, 'billing.plans': true, 'billing.startPlan': true, 'billing.changePlan': true, 'billing.keepPlan': true, 'billing.seats': true, 'billing.buySeats': true, 'billing.setSeat': true },
  // Only its pages need these, so they load with the first call.
  async () => (await import('./billing/calls')).default,
)
