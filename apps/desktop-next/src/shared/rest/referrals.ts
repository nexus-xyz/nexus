import { defineLater } from './api'

/** The referral program for this person. Every amount is the server's: the app knows none. */
export interface Program {
  tier: number
  foundingUser: boolean
  /** How many missions a new person finishes to unlock their discount. */
  missions: number
  /** What the new person gets. No name: the server did not send one, and the plan's id never stands in for it. */
  invitee: { planName?: string; interval: string; discountPercent: number }
  /** What this person gets. */
  referrer: { planName?: string; creditUsd: number; creditDays: number; freeMonthEvery: number }
  creditEarnedUsd: number
  towardFreeMonth: number
  /** Give a month, get a month. Undefined: this server gives none. */
  month?: GiftMonth
}
/** The free month a link gives to a new person, and then to who invited them. */
export interface GiftMonth {
  /** False: none is left for now. */
  open: boolean
  planName: string
  /** What the new person's plan renews at. */
  monthlyUsd: number
  startedThisYear: number
  yearlyLimit: number
}
export interface Joined {
  at: string
  /** Masked by the server (`b***@example.com`). */
  email?: string
  erased: boolean
  missionsDone?: number
  missionsComplete: boolean
  reward?: string
}
export interface Referrals {
  /** The last part of the link: the person's handle, or their code. */
  code: string
  /** False: the program is paused, and a link brings nobody in. */
  enabled: boolean
  people: Joined[]
  next?: string
  /** While sign-up is by invitation: how many more people the link lets in, and how many in all. */
  invitesLeft?: number
  invitesAllowed?: number
  program?: Program
  /** The free month a friend's link gave this person, until they start it. It starts in Billing of their own space. */
  ownMonth?: OwnMonth
}
export interface OwnMonth {
  planName: string
  /** When it can start. Undefined: now. */
  from?: string
}
export interface Missions {
  /** By the server's name for each, in its order. */
  list: { key: string; done: boolean }[]
  done?: number
  total?: number
  /** For a person who came through a link. */
  discount?: { percent: number; planName?: string; interval: string; unlocked: boolean; used: boolean }
}

declare module './api' {
  interface RestApi {
    /** Null: this server has no referrals. */
    'referrals.list': { params: { cursor?: string }; result: Referrals | null }
    'referrals.missions': { params: void; result: Missions | null }
  }
}

export default defineLater<'referrals'>({ 'referrals.list': true, 'referrals.missions': true }, async () => (await import('./referrals/calls')).default)
