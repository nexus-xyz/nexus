import { expect, it } from 'vitest'
import { referralsOf } from '@shared/rest/referrals/calls'
import { closed, countsOf, dollars, linkOf, missionsOf, monthTerms, nameOf, noneLeft, onX, ownWords, progressOf, rewardOf, termsOf } from './words'

const program = {
  tier: 1,
  foundingUser: true,
  missions: 5,
  invitee: { plan: 'v4_plus', planName: 'Plus', interval: 'month', discountPercent: 50 },
  referrer: { creditUsdPerInvitee: 1.5, creditExpiresDays: 60, plan: 'v4_plus', planName: 'Plus', freeMonthEvery: 3 },
  creditEarnedUsd: 4.5,
  towardNextFreeMonth: 2,
}
const read = (over: object = {}) => referralsOf({ code: 'x', program, ...over })

it("states the offer with the server's amounts", () => {
  expect(termsOf(read().program)).toEqual({
    title: 'Invite people, earn credit and free months of Plus',
    tier: 'Founding User · tier 1',
    foot: 'They get 50% off their first month of Plus after they finish 5 missions. You get $1.50 of promotional credit for each person who finishes the missions. It expires after 60 days. You get a free month of Plus for every 3 people who become paying customers. Nexus can change or end the program at any time.',
  })
})
it('names no plan by its id, and stays true without a name', () => {
  const bare = termsOf(read({ program: { ...program, foundingUser: false, invitee: { plan: 'v4_plus', discountPercent: 15 }, referrer: { ...program.referrer, planName: undefined } } }).program)
  expect(bare.tier).toBe('Tier 1')
  expect(bare.foot).toContain('15% off their first paid month')
  expect(bare.foot).toContain('a free month of a paid plan')
  expect(bare.foot).not.toContain('v4_plus')
})
it('promises nothing without the whole program, or while it is paused', () => {
  for (const broken of [undefined, {}, { ...program, missions: 0 }, { ...program, invitee: { discountPercent: 120 } }, { ...program, referrer: {} }]) {
    const list = read({ program: broken })
    expect(termsOf(list.program)).toEqual({ title: 'Invite people to Nexus', foot: 'Nexus can change or end the program at any time.' })
    expect(countsOf(list, 4, false).map((one) => one.label)).toEqual(['People joined'])
  }
  expect(read({ enabled: false }).program).toBeUndefined()
})
it('has no link to share when it lets nobody in', () => {
  expect(closed(read())).toBeUndefined()
  expect(closed(read({ invitesLeft: 2, invitesAllowed: 6 }))).toBeUndefined()
  expect(closed(read({ enabled: false }))?.title).toBe('Referrals are paused')
  expect(closed(read({ invitesLeft: 0, invitesAllowed: 6 }))).toMatchObject({ title: 'You used all your invitations', used: true })
  expect(closed(read({ invitesLeft: 0, invitesAllowed: 0 }))?.title).toBe("You don't have invitations yet")
  expect(closed(read({ invitesLeft: 0 }))?.used).toBeUndefined()
})
it('counts who joined, the credit, the free month and the invitations', () => {
  expect(countsOf(read({ invitesLeft: 4, invitesAllowed: 10 }), 6, true)).toEqual([
    { label: 'People joined', value: '6+' },
    { label: 'Credit earned', value: '$4.50' },
    { label: 'Next free month', value: '2', of: 'of 3', share: 2 / 3 },
    { label: 'Invitations used', value: '6', of: 'of 10', share: 0.6 },
  ])
  expect(countsOf(read({ invitesLeft: 0, invitesAllowed: 6 }), 6, false).at(-1)).toMatchObject({ value: '6', out: true })
  expect(countsOf(read({ invitesLeft: 3 }), 0, false).at(-1)).toEqual({ label: 'Invitations left', value: '3' })
})
it('says who joined, and how far they are', () => {
  const { people, program: offer } = read({
    referred: [
      { joinedAt: '1', email: 'b***@example.com', missionsDone: 9 },
      { joinedAt: '2', email: null, erased: true },
      { joinedAt: '3', email: null, erased: false, missionsComplete: true },
      { joinedAt: '4' },
      { email: 'no date' },
    ],
  })
  expect(people.map(nameOf)).toEqual(['b***@example.com', 'Deleted account', 'Email pending', 'Deleted account'])
  expect(people.map((one) => progressOf(one, offer))).toEqual(['5 of 5', '', 'All done', ''])
  expect(progressOf(people[0]!, undefined)).toBe('')
})
it('shows the missions it can name, and what they unlock', () => {
  const list = [
    { key: 'real_task', done: true },
    { key: 'toString', done: false },
    { key: 'cloud_session', done: false },
  ]
  const discount = { percent: 50, planName: 'Plus', interval: 'month', unlocked: false, used: false }
  expect(missionsOf({ list, total: 5, discount })).toEqual({
    rows: [
      { label: 'Finish a real task with an agent', done: true },
      { label: 'Start a cloud session', done: false },
    ],
    count: '1 of 5 done',
    unlocks: 'Finish all 5 missions to unlock 50% off your first month of Plus.',
  })
  expect(missionsOf({ list, discount: { ...discount, unlocked: true } })?.unlocks).toBe('You unlocked 50% off your first month of Plus.')
  expect(missionsOf({ list, discount: { ...discount, used: true } })?.unlocks).toBe('You used your 50% off your first month of Plus.')
  expect(missionsOf({ list: [{ key: 'new_one', done: true }] })).toBeUndefined()
})
it('makes the links, with the handle before the code', () => {
  expect(linkOf('https://nexus.example/', read({ handle: 'ada b' }).code)).toBe('https://nexus.example/r/ada%20b')
  expect(onX('https://n.co/r/x')).toBe('https://x.com/intent/post?text=Join%20me%20on%20Nexus%3A%20https%3A%2F%2Fn.co%2Fr%2Fx')
  expect([0, 1, 1.5, 0.25].map(dollars)).toEqual(['$0', '$1', '$1.50', '$0.25'])
  expect(() => referralsOf({})).toThrow()
})

it('uses reported rewards independently of mission progress', () => {
  const referred = [{ reward: 'not_rewarded', rewarded: true }, { rewarded: true }, { rewarded: false }, { missionsComplete: true }]
  const people = read({ referred: referred.map((one) => ({ joinedAt: '2026-01-01', ...one })) }).people
  expect(people.map((one) => rewardOf(one.reward))).toEqual(['Not rewarded', 'Rewarded', 'Pending', 'Unavailable'])
})
it('gives a month only with its price and name, and says what it renews at', () => {
  const month = { open: true, plan: 'v4_plus', planName: 'Plus', monthlyUsd: 20, startedThisYear: 2, yearlyLimit: 12 }
  const read = (over: object) => referralsOf({ code: 'x', program: { ...program, month: { ...month, ...over } } }).program!.month
  expect(monthTerms(read({})!, false).foot).toBe('They add a card, and it renews at $20 a month unless they cancel.')
  expect(monthTerms(read({})!, true).foot).toBe('')
  expect(read({ monthlyUsd: null })).toBeUndefined()
  expect(read({ planName: null })).toBeUndefined()
  expect(noneLeft(read({ open: false, startedThisYear: 12 })!)).toContain('all 12')
  expect(noneLeft(read({ open: false })!)).toContain('next month')
})
it("shows a person's own free month until it starts, and nothing that an older server does not say", () => {
  expect(read().ownMonth).toBeUndefined()
  for (const broken of [{}, { state: 'offered' }, { state: 'waits', planName: 'Plus' }, { state: 'running', planName: 'Plus' }]) expect(read({ ownMonth: broken }).ownMonth).toBeUndefined()
  const now = read({ ownMonth: { state: 'offered', planName: 'Plus' } }).ownMonth!
  expect(ownWords(now, true, (at) => at)).toEqual({ label: 'Your free month of Plus is waiting', hint: 'It starts in your Personal space.' })
  expect(ownWords(now, false, (at) => at).hint).toBeUndefined()
  const later = read({ enabled: false, ownMonth: { state: 'waits', planName: 'Plus', startsFrom: '2027-01-01' } }).ownMonth!
  expect(ownWords(later, true, (at) => at)).toEqual({ label: 'Your free month of Plus is saved', hint: 'You can start it from 2027-01-01.' })
})
