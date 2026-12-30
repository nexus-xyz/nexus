import { event, KIM, meeting, OUTSIDE } from '../routes/meetings'
import { SAM } from '../routes/account'
import type { World } from '../world'
import nexus from './nexus-many'

// Two weeks of calls: some to come, one that goes on, and the notes of those that are over.

const DAY = 1440
const say = (seq: number, speaker: string, text: string) => ({ seq, channel: 'call', speaker, startMs: seq * 14_000, endMs: seq * 14_000 + 9_000, text })
const TALK = [
  ['p1', 'Good morning. Let us start with the new prices.'],
  ['p2', 'The page is ready. I only wait for the final numbers of the Team plan.'],
  ['p3', 'We would like to see them before Friday, if that works for you.'],
  ['p1', 'It does. Nexus, when did we say that the prices go live?'],
  ['p2', 'I will write to our own customers on Thursday, so nobody is surprised.'],
] as const
const item = (id: string, text: string, state: string, owner?: typeof KIM & { email: string }) => ({ id, text, state, ownerEmail: owner?.email ?? null, ownerUserId: owner?.userId ?? null, sessionId: null })
const kim = { ...KIM, email: 'kim@example.com' }
const pricing = {
  summary: {
    bullets: ['The new pricing page is ready and waits for the numbers of the Team plan.', 'Northwind wants to see the prices before they go live.', 'Customers hear about the change one day before it happens.'],
    decisions: ['The new prices go live on Friday, January 8.', 'The Free plan stays as it is.'],
  },
  actionItems: [item('mai_1', 'Send Dana the final prices of the Team plan', 'open'), item('mai_2', 'Write to customers about the new prices', 'started', kim), item('mai_3', 'Move the pricing page to the new menu', 'done', kim), item('mai_4', 'Ask for a legal review', 'dismissed')],
  speakers: [
    { channel: 'call', label: 'p1', name: SAM.name, guessed: false },
    { channel: 'call', label: 'p2', name: 'Kim Lee', guessed: true },
  ],
  participants: [{ label: 'p1', displayName: SAM.name }],
  asks: [
    { id: 'ask_1', askerLabel: 'p1', text: 'When did we say that the prices go live?', state: 'answered', reason: null, answer: 'On Friday, January 8. You decided it last week.' },
    { id: 'ask_2', askerLabel: 'p1', text: 'Who is on call that day?', state: 'refused', reason: 'guests_present', answer: null },
  ],
  turns: TALK.map(([who, text], seq) => say(seq, who, text)),
}
const guests = (all: ReturnType<typeof meeting>) => [...all.attendees, OUTSIDE]
const base = meeting('mtg_pricing', 'Pricing with Northwind', -DAY + 120)
const weekly = { connector: 'google-calendar', eventId: 'weekly_0', seriesKey: 'weekly' }

export default {
  ...nexus,
  rest: {
    ...(nexus as World).rest,
    meetings: {
      on: true,
      calendar: 'ready',
      joins: true,
      settings: { autoJoin: 'off', externalGuests: 'allowed' },
      events: [
        event('standup', 'Standup', -10, 30, { meeting: 'mtg_now' }),
        event('design', 'Design review', 240, 60, { attendeeCount: 6 }),
        event('weekly_1', 'Weekly sync', DAY + 180, 30, { calendar: { ...event('weekly_1', '', DAY + 180, 30).calendar, seriesKey: 'weekly' } }),
        event('kim', 'Kim and Sam', DAY + 300, 30, { attendeeCount: 2, oneOnOne: true, meeting: 'mtg_kim' }),
        event('sales', 'Call with a new customer', 2 * DAY + 60, 45, { outsideInvitees: 2, canAdd: false, cannotAddReason: 'guests_not_allowed' }),
        event('lunch', 'Team lunch', 3 * DAY + 240, 60, { canAdd: false, cannotAddReason: 'no_meet_link' }),
        event('pricing', 'Pricing with Northwind', -DAY + 120, 45, { attendeeCount: 3, outsideInvitees: 1, meeting: 'mtg_pricing', canAdd: false, cannotAddReason: 'over' }),
      ],
      meetings: [
        meeting('mtg_kim', 'Kim and Sam', DAY + 300, { state: 'scheduled', endReason: null, recorder: KIM, mine: false }),
        meeting('mtg_now', 'Standup', -10, { state: 'recording', endReason: null, turns: pricing.turns.slice(0, 2), speakers: pricing.speakers }),
        { ...base, ...pricing, attendees: guests(base) },
        meeting('mtg_weekly', 'Weekly sync', -2 * DAY, { recorder: KIM, mine: false, calendar: weekly, summary: { bullets: ['Search is faster since Monday.'], decisions: [] }, actionItems: [item('mai_5', 'Check the search numbers again', 'open', { userId: SAM.id, name: SAM.name, email: SAM.email }), item('mai_6', 'Write the release notes', 'open', kim)] }),
        meeting('mtg_retro', 'Retro', -3 * DAY, { state: 'failed', failure: 'summary_failed', calendar: { ...weekly, eventId: 'retro_0', seriesKey: 'retro' }, turns: pricing.turns.slice(0, 1) }),
        meeting('mtg_board', 'Board preparation', -4 * DAY, { state: 'missed', missReason: 'not_admitted', endReason: null }),
      ],
      series: [{ seriesKey: 'weekly', title: 'Weekly sync', autoStart: true, sendToMembers: true, alwaysSendTo: ['dana@northwind.example'], slackChannel: 'C0123456789' }],
      recipients: { mtg_pricing: { confirmedAt: null, recipients: [{ email: OUTSIDE.email, name: OUTSIDE.name, source: 'invitee', confirmed: false, deliveredAt: null }, { email: 'finance@northwind.example', name: null, source: 'series', confirmed: true, deliveredAt: null }] } },
    },
  },
} satisfies World
