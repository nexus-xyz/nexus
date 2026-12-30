import { expect, test } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import meetings, { type Calendar, type MeetingDetail, type MeetingPage } from './meetings'

const says = (answer: unknown) => ({ get: async () => answer, post: async () => answer, put: async () => answer }) as unknown as Rest
const refuses = (status: number, code: string) => {
  const no = async () => Promise.reject(new GatewayError('server words', status, code, null))
  return { get: no, post: no, put: no } as unknown as Rest
}
const event = { connector: 'google-calendar', eventId: 'e1', seriesKey: null, startsAt: '2026-12-30T10:00:00Z', endsAt: '2026-12-30T10:30:00Z', meetingUrl: 'https://meet.google.com/abc' }
const meeting = { id: 'mtg_1', title: 'Weekly', state: 'scheduled', source: 'bot', recorder: { userId: 'u_1', name: null }, mine: true, attendees: [], scheduledFor: '2026-12-30T10:00:00Z', startedAt: '2026-12-30T09:59:00Z' }

test('a server without meetings has none, and any other failure is said', async () => {
  const status = (rest: Rest) => meetings['meetings.status']!(undefined, rest)
  expect(await status(refuses(404, 'meetings_disabled'))).toBeNull()
  expect(await status(refuses(503, 'meetings_disabled'))).toBeNull()
  await expect(status(refuses(503, 'other'))).rejects.toThrow()
  expect(await status(says({ enabled: true, bot: { available: false, reason: 'calendar_not_connected' } }))).toEqual({ enabled: true, blocked: 'calendar_not_connected' })
})

test('a calendar that is not connected is something to do, not an error', async () => {
  const read = (rest: Rest) => meetings['meetings.calendar']!({ from: 'a', to: 'b' }, rest) as Promise<Calendar>
  expect(await read(refuses(409, 'meetings_calendar_not_connected'))).toEqual({ needs: 'connect' })
  expect(await read(refuses(403, 'meetings_calendar_unavailable'))).toEqual({ needs: 'admin' })
  await expect(read(refuses(502, 'meetings_calendar_failed'))).rejects.toThrow()
  // One without a time cannot be placed.
  expect(await read(says({ entries: [{ calendar: event, title: 'Weekly', canAdd: true }, { calendar: { ...event, startsAt: null }, title: 'Odd' }] }))).toMatchObject({ entries: [{ event, title: 'Weekly', canAdd: true }] })
})

test('a meeting in a state that is new to this app is left out of the list', async () => {
  const page = (await meetings['meetings.list']!({}, says({ meetings: [meeting, { ...meeting, id: 'mtg_2', state: 'transcoding' }], next: null }))) as MeetingPage
  expect(page).toMatchObject({ meetings: [{ id: 'mtg_1', startedAt: '2026-12-30T10:00:00Z' }], next: undefined })
})

test('one meeting: gone is no error, and who spoke or asked in the call has their name', async () => {
  const get = (rest: Rest) => meetings['meetings.get']!({ id: 'mtg_1' }, rest) as Promise<MeetingDetail | null>
  expect(await get(refuses(404, 'meeting_not_found'))).toBeNull()
  const whole = await get(says({ ...meeting, state: 'ready', summary: { bullets: ['One'], decisions: [] }, actionItems: [{ id: 'mai_1', text: 'Do it', state: 'open' }], participants: [{ label: 'p1', displayName: 'Kim' }], asks: [{ id: 'a1', askerLabel: 'p1', text: 'When?', state: 'answered', answer: 'Friday' }], turns: [{ seq: 0, channel: 'call', speaker: 'p1', startMs: 0, text: 'Hi' }], speakers: [], nextAfter: 499 }))
  expect(whole).toMatchObject({ summary: { bullets: ['One'] }, items: [{ ownerEmail: '', state: 'open' }], asked: [{ by: 'Kim', answer: 'Friday' }], speakers: [{ label: 'p1', name: 'Kim', guessed: false }], next: 499 })
})

test('a refusal is said in words, and a link that is no link is refused', async () => {
  await expect(meetings['meetings.control']!({ id: 'mtg_1', action: 'pause' }, refuses(409, 'meeting_state_conflict'))).rejects.toThrow('The meeting changed in the meantime.')
  await expect(meetings['meetings.control']!({ id: 'mtg_1', action: 'pause' }, refuses(500, 'x'))).rejects.toThrow('server words')
  await expect(meetings['meetings.link']!({ id: 'mtg_1' }, says({ path: '//evil.example/m' }))).rejects.toThrow('no link')
  expect(await meetings['meetings.link']!({ id: 'mtg_1' }, says({ path: `/m/${'a'.repeat(32)}` }))).toEqual({ path: `/m/${'a'.repeat(32)}` })
})
