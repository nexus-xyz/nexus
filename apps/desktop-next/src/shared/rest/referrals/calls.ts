import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import { bool, list, num, obj, query, str } from '../read'
import type { GiftMonth, OwnMonth, Program, Referrals } from '../referrals'

const none = (error: unknown) => {
  if (error instanceof GatewayError && error.status === 404) return null
  throw error
}
const amount = (value: unknown) => {
  const n = num(value)
  return n !== undefined && n >= 0 ? n : undefined
}
/** How many of something. */
const whole = (value: unknown) => {
  const n = amount(value)
  return n !== undefined && Number.isInteger(n) ? n : undefined
}
const name = (value: unknown) => str(value).trim() || undefined

/** Nothing without the plan's name and price: an offer that renews says what it renews at. */
function monthOf(value: unknown): GiftMonth | undefined {
  const o = obj(value)
  const [planName, monthlyUsd] = [name(o.planName), amount(o.monthlyUsd)]
  if (!planName || !monthlyUsd) return undefined
  return { open: bool(o.open), planName, monthlyUsd, startedThisYear: whole(o.startedThisYear) ?? 0, yearlyLimit: whole(o.yearlyLimit) ?? 0 }
}

function ownMonthOf(value: unknown): OwnMonth | undefined {
  const o = obj(value)
  const [planName, from] = [name(o.planName), name(o.startsFrom)]
  if (!planName || !(o.state === 'offered' || (o.state === 'waits' && from))) return undefined
  return { planName, ...(o.state === 'waits' && { from }) }
}

/** Nothing when one of its terms is missing: then the page promises nothing. */
function programOf(value: unknown): Program | undefined {
  const o = obj(value)
  const invitee = obj(o.invitee)
  const referrer = obj(o.referrer)
  const [tier, missions, discountPercent] = [whole(o.tier), whole(o.missions), whole(invitee.discountPercent)]
  const [creditUsd, creditDays, freeMonthEvery] = [amount(referrer.creditUsdPerInvitee), whole(referrer.creditExpiresDays), whole(referrer.freeMonthEvery)]
  const month = monthOf(o.month)
  if (tier === undefined || !missions || !discountPercent || discountPercent > 100 || creditUsd === undefined || creditDays === undefined || !freeMonthEvery) return undefined
  return {
    tier,
    foundingUser: bool(o.foundingUser),
    missions,
    invitee: { planName: name(invitee.planName), interval: name(invitee.interval) ?? 'month', discountPercent },
    referrer: { planName: name(referrer.planName), creditUsd, creditDays, freeMonthEvery },
    creditEarnedUsd: amount(o.creditEarnedUsd) ?? 0,
    towardFreeMonth: Math.min(whole(o.towardNextFreeMonth) ?? 0, freeMonthEvery),
    ...(month && { month }),
  }
}

export function referralsOf(value: unknown): Referrals {
  const o = obj(value)
  const code = str(o.handle) || str(o.code)
  if (!code) throw new Error('The server sent no invite link. Try again later.')
  const enabled = o.enabled !== false
  return {
    code,
    enabled,
    people: list(o.referred)
      .filter((one) => str(one.joinedAt))
      .map((one) => ({ at: str(one.joinedAt), email: name(one.email), erased: typeof one.erased === 'boolean' ? one.erased : !name(one.email), missionsDone: whole(one.missionsDone), missionsComplete: bool(one.missionsComplete), reward: name(one.reward) ?? (one.rewarded === true ? 'rewarded' : one.rewarded === false ? 'pending' : undefined) })),
    next: name(o.nextCursor),
    invitesLeft: whole(o.invitesLeft),
    invitesAllowed: whole(o.invitesAllowed),
    program: enabled ? programOf(o.program) : undefined,
    ownMonth: ownMonthOf(o.ownMonth),
  }
}

export default defineRest<'referrals'>({
  'referrals.list': ({ cursor }, rest) => rest.get(`/v1/referrals${query({ cursor })}`).then(referralsOf, none),
  'referrals.missions': (_, rest) =>
    rest.get('/v1/missions').then((value) => {
      const o = obj(value)
      const { discountPercent, planName, interval, unlocked, used } = obj(o.referral)
      const percent = whole(discountPercent)
      return {
        list: list(o.missions).map((one) => ({ key: str(one.key), done: bool(one.done) })),
        done: whole(o.done),
        total: whole(o.total),
        ...(percent && { discount: { percent, planName: name(planName), interval: name(interval) ?? 'month', unlocked: bool(unlocked), used: bool(used) } }),
      }
    }, none),
})
