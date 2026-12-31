import type { GiftMonth, Joined, Missions, OwnMonth, Program, Referrals } from '@shared/rest/referrals'

// The words of the referral program, as the website has them. No amount is written here.

export const dollars = (usd: number) => `$${usd.toFixed(2).replace(/\.00$/, '')}`
/** "first month of Plus", or without the plan's name "first paid month". */
const firstPeriod = (plan: string | undefined, interval: string) => (plan ? `first ${interval} of ${plan}` : `first paid ${interval}`)
const people = (n: number) => `${n} ${n === 1 ? 'person' : 'people'}`

export function termsOf(program: Program | undefined) {
  const changes = 'Nexus can change or end the program at any time.'
  if (!program) return { title: 'Invite people to Nexus', foot: changes }
  const { invitee, referrer, missions } = program
  const plan = referrer.planName
  return {
    title: `Invite people, earn credit and free months${plan ? ` of ${plan}` : ''}`,
    tier: program.foundingUser ? `Founding User · tier ${program.tier}` : `Tier ${program.tier}`,
    foot: [
      `They get ${invitee.discountPercent}% off their ${firstPeriod(invitee.planName, invitee.interval)} after they finish ${missions} missions.`,
      `You get ${dollars(referrer.creditUsd)} of promotional credit for each person who finishes the missions. It expires after ${referrer.creditDays} days.`,
      `You get a free month of ${plan ?? 'a paid plan'} for every ${people(referrer.freeMonthEvery)} who become${referrer.freeMonthEvery === 1 ? 's a paying customer' : ' paying customers'}.`,
      changes,
    ].join(' '),
  }
}

/** Why there is no link to share. Nothing: it works. */
export function closed({ enabled, invitesLeft, invitesAllowed }: Referrals): { title: string; body: string; used?: true } | undefined {
  if (!enabled) return { title: 'Referrals are paused', body: 'New people are not counted for now. The people who already joined are below.' }
  if (invitesLeft !== 0) return undefined
  if (invitesAllowed) return { title: 'You used all your invitations', body: `All ${invitesAllowed} of your invitations are used. Your link lets nobody new in until Nexus approves more.`, used: true }
  return { title: "You don't have invitations yet", body: 'New accounts need an invitation for now. Your link works once Nexus approves invitations for you.' }
}

export interface Count {
  label: string
  value: string
  of?: string
  /** How full its bar is, 0 to 1. */
  share?: number
  /** Nothing is left. */
  out?: boolean
}

export function countsOf({ program, invitesLeft: left, invitesAllowed }: Referrals, joined: number, more: boolean): Count[] {
  const counts: Count[] = [{ label: 'People joined', value: `${joined}${more ? '+' : ''}` }]
  if (program) {
    const every = program.referrer.freeMonthEvery
    counts.push({ label: 'Credit earned', value: dollars(program.creditEarnedUsd) }, { label: 'Next free month', value: String(program.towardFreeMonth), of: `of ${every}`, share: program.towardFreeMonth / every })
  }
  if (left !== undefined && invitesAllowed) {
    const all = Math.max(invitesAllowed, left)
    counts.push({ label: 'Invitations used', value: String(all - left), of: `of ${all}`, share: (all - left) / all, ...(left === 0 && { out: true }) })
  } else if (left) counts.push({ label: 'Invitations left', value: String(left) })
  return counts
}

export const nameOf = ({ email, erased }: Joined) => email ?? (erased ? 'Deleted account' : 'Email pending')
export function progressOf({ missionsComplete, missionsDone }: Joined, program: Program | undefined) {
  if (!program) return ''
  if (missionsComplete) return 'All done'
  return missionsDone === undefined ? '' : `${Math.min(missionsDone, program.missions)} of ${program.missions}`
}

const MISSIONS: Record<string, string> = {
  real_task: 'Finish a real task with an agent',
  five_sessions: 'Run five agent sessions on three different days',
  cloud_session: 'Start a cloud session',
  assistant: 'Ask Nexus something',
  outside_model: 'Use a model outside your own subscriptions',
}

/** The missions this app has words for. A newer server's others count in the total. */
export function missionsOf({ list, done, total, discount }: Missions) {
  const rows = list.flatMap(({ key, done: is }) => (Object.hasOwn(MISSIONS, key) ? [{ label: MISSIONS[key]!, done: is }] : []))
  if (rows.length === 0) return undefined
  const all = total || list.length
  const off = discount && `${discount.percent}% off your ${firstPeriod(discount.planName, discount.interval)}`
  return {
    rows,
    count: `${Math.min(done ?? list.filter((one) => one.done).length, all)} of ${all} done`,
    unlocks: off && (discount.used ? `You used your ${off}.` : discount.unlocked ? `You unlocked ${off}.` : `Finish all ${all} missions to unlock ${off}.`),
  }
}

export const linkOf = (site: string, code: string) => `${site.replace(/\/+$/, '')}/r/${encodeURIComponent(code)}`
export const onX = (link: string) => `https://x.com/intent/post?text=${encodeURIComponent(`Join me on Nexus: ${link}`)}`

export function rewardOf(reward?: string) {
  if (reward === 'rewarded') return 'Rewarded'
  if (reward === 'pending') return 'Pending'
  if (reward === 'not_rewarded') return 'Not rewarded'
  return 'Unavailable'
}

/** Give a month, get a month: what both get, and when. The price is left out where nothing may be sold. */
export function monthTerms({ planName, monthlyUsd, startedThisYear, yearlyLimit }: GiftMonth, unpriced: boolean) {
  return {
    line: `Your friend gets a month of ${planName} free. You get one once they pay for theirs.`,
    foot: unpriced ? '' : `They add a card, and it renews at ${dollars(monthlyUsd)} a month unless they cancel.`,
    given: (joined: string) => (startedThisYear ? `${startedThisYear} of your ${yearlyLimit} months this year are given.` : joined === '0' && yearlyLimit ? `You can give ${yearlyLimit} a year.` : ''),
  }
}
/** Why a link gives no month now. */
export const noneLeft = ({ startedThisYear, yearlyLimit }: GiftMonth) => (yearlyLimit && startedThisYear >= yearlyLimit ? `You gave all ${yearlyLimit} of your free months this year.` : "This month's free months are all taken. Your link gives them again next month.")

/** The person's own free month, until they start it. `away`: they are in another organization, and it starts in their own. */
export const ownWords = ({ planName, from }: OwnMonth, away: boolean, day: (at: string) => string) =>
  from ? { label: `Your free month of ${planName} is saved`, hint: `You can start it from ${day(from)}.` } : { label: `Your free month of ${planName} is waiting`, hint: away ? 'It starts in your Personal space.' : undefined }
