import type { Routes } from '../routes'

const day = (n: number) => `2026-12-${String(n).padStart(2, '0')}T10:00:00Z`
const first = Array.from({ length: 6 }, (_, at) => ({ joinedAt: day(20 - at), email: `${'bcdjmr'[at]}***@example.com`, erased: false, missionsDone: [2, 5, 0, 5, 3, 1][at], missionsComplete: at === 1 || at === 3 }))

export default {
  'GET /v1/referrals': ({ query, world }) =>
    query.get('cursor')
      ? { code: 'k7Qm2x', handle: 'sam', enabled: true, referred: [{ joinedAt: day(4), email: null, erased: true }, { joinedAt: day(3), email: null, erased: false, missionsDone: 0 }], nextCursor: null }
      : {
          code: 'k7Qm2x',
          handle: 'sam',
          enabled: true,
          referred: first,
          nextCursor: 'cur_2',
          invitesLeft: 4,
          invitesAllowed: 10,
          ...(world.rest?.ownMonth ? { ownMonth: world.rest.ownMonth } : {}),
          program: {
            tier: 1,
            foundingUser: true,
            missions: 5,
            invitee: { plan: 'v4_plus', planName: 'Plus', interval: 'month', discountPercent: 50 },
            referrer: { creditUsdPerInvitee: 1.5, creditExpiresDays: 60, plan: 'v4_plus', planName: 'Plus', freeMonthEvery: 3 },
            creditEarnedUsd: 3,
            towardNextFreeMonth: 2,
            ...(world.rest?.gives as object | undefined),
          },
        },
  'GET /v1/missions': () => ({
    missions: [
      { key: 'real_task', done: true },
      { key: 'five_sessions', done: true },
      { key: 'cloud_session', done: false },
      { key: 'assistant', done: true },
      { key: 'outside_model', done: false },
    ],
    done: 3,
    total: 5,
    referral: { discountPercent: 50, planName: 'Plus', interval: 'month', unlocked: false, used: false },
  }),
} satisfies Routes
