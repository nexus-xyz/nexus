import { expect, test } from 'vitest'
import type { CalendarEntry, Meeting } from '@shared/rest/meetings'
import { addable, askFor, clockOf, controlsOf, linesOf, mayChange, nameIn, ownerOf, readsAgain, seriesIn, split, voicesOf } from './words'

const meeting = (over: Partial<Meeting> = {}): Meeting => ({ id: 'mtg_1', title: 'Weekly', state: 'recording', bot: true, by: { userId: 'u_kim', name: 'Kim' }, mine: false, seriesKey: '', attendees: [{ email: 'Sam@acme.com', name: 'Sam', userId: 'u_sam' }], startedAt: '2026-12-29T10:00:00Z', endReason: '', partial: false, failure: '', guests: false, linkAt: '', ...over })
const entry = (startsAt: string, endsAt: string, over: Partial<CalendarEntry> = {}): CalendarEntry => ({ event: { connector: 'google-calendar', eventId: startsAt, seriesKey: null, startsAt, endsAt, meetingUrl: null }, title: startsAt, attendees: 2, oneOnOne: true, outside: 0, canAdd: true, ...over })

test('who was invited controls Nexus in the call, and nobody else', () => {
  expect(controlsOf(meeting(), 'u_sam')).toEqual(['pause', 'remove'])
  expect(controlsOf(meeting({ state: 'paused' }), 'u_sam')).toEqual(['resume', 'remove'])
  expect(controlsOf(meeting({ state: 'scheduled' }), 'u_sam')).toEqual(['remove'])
  expect(controlsOf(meeting(), 'u_admin')).toEqual([])
  // Before the server said who this is, an invited guest from outside has the same empty id.
  expect(controlsOf(meeting({ attendees: [{ email: 'x@else.com', name: '', userId: '' }] }), '')).toEqual([])
  // Nobody can remove an app that listens on somebody's own computer.
  expect(controlsOf(meeting({ bot: false, mine: true }), 'u_kim')).toEqual(['pause'])
  expect(controlsOf(meeting({ state: 'ready', mine: true }), 'u_kim')).toEqual([])
})

test('an item without an owner is changed by who recorded the meeting alone', () => {
  const item = { id: 'mai_1', text: 'Write it down', ownerEmail: '', ownerId: '', state: 'open' as const }
  expect(mayChange(meeting(), item, '')).toBe(false)
  expect(mayChange(meeting(), item, 'u_sam')).toBe(false)
  expect(mayChange(meeting({ mine: true }), item, 'u_kim')).toBe(true)
  expect(mayChange(meeting(), { ...item, ownerId: 'u_sam' }, 'u_sam')).toBe(true)
  expect(ownerOf(meeting(), { ...item, ownerEmail: 'sam@acme.com' })).toBe('Sam')
  expect(askFor('Weekly', item)).toContain('Write it down')
})

test('a call that goes on is still to come, and what is over has the latest first', () => {
  const now = Date.parse('2026-12-29T10:15:00Z')
  const all = [entry('2026-12-28T09:00:00Z', '2026-12-28T10:00:00Z'), entry('2026-12-30T09:00:00Z', '2026-12-30T10:00:00Z'), entry('2026-12-29T10:00:00Z', '2026-12-29T10:30:00Z'), entry('2026-12-29T08:00:00Z', '2026-12-29T09:00:00Z')]
  const { upcoming, past } = split(all, now)
  expect(upcoming.map(({ title }) => title)).toEqual(['2026-12-29T10:00:00Z', '2026-12-30T09:00:00Z'])
  expect(past.map(({ title }) => title)).toEqual(['2026-12-29T08:00:00Z', '2026-12-28T09:00:00Z'])
})

test('Nexus is added once, and again only after it missed the call', () => {
  const by = { userId: 'u_kim', name: 'Kim' }
  const at = ['2026-12-30T09:00:00Z', '2026-12-30T10:00:00Z'] as const
  expect(addable(entry(...at))).toBe(true)
  expect(addable(entry(...at, { meeting: { id: 'mtg_1', state: 'scheduled', by } }))).toBe(false)
  expect(addable(entry(...at, { meeting: { id: 'mtg_1', state: 'missed', by } }))).toBe(true)
  expect(addable(entry(...at, { canAdd: false }))).toBe(false)
})

test('the page says why a meeting has less than it should', () => {
  expect(linesOf(meeting({ state: 'missed', missed: 'not_admitted' }))).toEqual([{ text: 'Nobody let Nexus in within 10 minutes.', bad: true }])
  expect(linesOf(meeting({ state: 'ready', endReason: 'guests_joined', partial: true }))).toHaveLength(2)
  expect(linesOf(meeting({ state: 'failed', failure: 'new_reason' }))).toEqual([{ text: "Nexus couldn't write the notes.", bad: true }])
  expect(linesOf(meeting({ state: 'ready' }))).toEqual([])
  expect([readsAgain('scheduled'), readsAgain('summarizing'), readsAgain('ready'), readsAgain(undefined)]).toEqual([30_000, 5_000, false, false])
})

test('each voice is named once, also one that only the transcript has', () => {
  const turn = (speaker: string, seq: number) => ({ seq, channel: 'call', speaker, startMs: 0, text: 'Hi' })
  const turns = [turn('A', 0), turn('B', 1), turn('B', 2)]
  const voices = voicesOf([{ channel: 'call', label: 'A', name: 'Kim', guessed: true }], turns)
  expect(voices).toHaveLength(2)
  expect(turns.map((one) => nameIn(voices, one))).toEqual(['Kim', 'Speaker B', 'Speaker B'])
  expect([clockOf(245_000), clockOf(3_729_000)]).toEqual(['4:05', '1:02:09'])
})

test('a recurring meeting without settings starts from what the server has', () => {
  const saved = { key: 's1', title: '', autoStart: true, sendToMembers: false, alwaysSendTo: ['a@b.co'], slackChannel: '' }
  const all = seriesIn([saved], [meeting({ seriesKey: 's1', title: 'Weekly' }), meeting({ seriesKey: 's2', title: 'Retro' }), meeting({ seriesKey: 's2', title: 'Retro' }), meeting()])
  expect(all).toEqual([{ ...saved, title: 'Weekly' }, { key: 's2', title: 'Retro', autoStart: false, sendToMembers: true, alwaysSendTo: [], slackChannel: '' }])
})
