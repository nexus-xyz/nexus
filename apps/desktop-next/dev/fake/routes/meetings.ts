import { START, timeIn } from '../data'
import { part, Refused, type Request, type Routes } from '../routes'
import type { World } from '../world'
import { here, orgs, SAM } from './account'

// Meetings, with Gateway's own rules of who may do what: the one who added Nexus, a member who was invited, and an
// owner or admin, who may read and delete.

type Json = Record<string, unknown>
const at = (minutes: number) => new Date(START + minutes * 60_000).toISOString()
const KIM = { userId: 'u_kim', name: 'Kim Lee' }
const ME = { userId: SAM.id, name: SAM.name }
const guest = (email: string, name: string | null, userId: string | null = null) => ({ email, name, userId, organizer: false })
const TEAM = [guest(SAM.email, SAM.name, SAM.id), guest('kim@example.com', 'Kim Lee', 'u_kim')]
export const OUTSIDE = guest('dana@northwind.example', 'Dana Cole')

export interface Meeting extends Json {
  id: string
  title: string
  state: string
  mine: boolean
  recorder: { userId: string; name: string | null }
  attendees: ReturnType<typeof guest>[]
  actionItems: Json[]
  speakers: Json[]
  turns: Json[]
  calendar: Json | null
}
export const meeting = (id: string, title: string, minutes: number, more: Partial<Meeting> = {}): Meeting => ({
  id,
  title,
  state: 'ready',
  source: 'bot',
  recorder: ME,
  mine: true,
  calendar: null,
  attendees: TEAM,
  scheduledFor: at(minutes),
  startedAt: at(minutes),
  endReason: 'call_ended',
  partial: false,
  failure: null,
  missReason: null,
  guestsPresent: false,
  publicLinkAt: null,
  summary: null,
  actionItems: [],
  speakers: [],
  turns: [],
  participants: [],
  asks: [],
  ...more,
})
export const event = (id: string, title: string, minutes: number, long: number, more: Json = {}) => ({
  calendar: { connector: 'google-calendar', eventId: id, seriesKey: null as string | null, startsAt: at(minutes), endsAt: at(minutes + long), meetingUrl: `https://meet.google.com/${id}` },
  title,
  attendeeCount: 4,
  oneOnOne: false,
  outsideInvitees: 0,
  meeting: null as string | null,
  canAdd: true,
  cannotAddReason: null as string | null,
  ...more,
})

interface State {
  /** `null`: this server has no meetings. */
  on: boolean | null
  calendar: 'ready' | 'not_connected' | 'unavailable' | 'failed'
  /** Nexus can join calls. */
  joins: boolean
  events: ReturnType<typeof event>[]
  meetings: Meeting[]
  series: Json[]
  recipients: Record<string, { recipients: Json[]; confirmedAt: string | null }>
  settings: { autoJoin: string; externalGuests: string }
}
export const meetingsOf = (world: World) => part(world, 'meetings', (): State => ({ on: true, calendar: 'ready', joins: true, events: [], meetings: [], series: [], recipients: {}, settings: { autoJoin: 'off', externalGuests: 'allowed' } }))
const on = (world: World) => {
  const state = meetingsOf(world)
  if (!state.on) throw new Refused(503, 'meetings_disabled', 'meetings are off on this server')
  return state
}
const role = (world: World) => orgs(world).find(({ id }) => id === here(world).id)?.role
const one = ({ world, params }: Request) => {
  const found = on(world).meetings.find(({ id }) => id === params.id)
  if (!found) throw new Refused(404, 'meeting_not_found', 'no such meeting')
  return found
}
const recorder = (request: Request) => {
  const found = one(request)
  if (!found.mine) throw new Refused(403, 'meeting_recorder_only', 'only the recorder may do this')
  return found
}
const conflict = () => new Refused(409, 'meeting_state_conflict', 'the meeting is in another state')
const control = (from: string[], to: (state: string) => Json) => (request: Request) => {
  const found = one(request)
  if (!found.mine && !found.attendees.some(({ userId }) => userId === SAM.id)) throw new Refused(403, 'meeting_recorder_only', 'only the recorder or an attendee may do this')
  if (!from.includes(found.state)) throw conflict()
  return Object.assign(found, to(found.state))
}
const settings = (world: World) => {
  const { settings } = meetingsOf(world)
  return { ...settings, effective: settings }
}
const PAGE = 50
const TURNS = 500

export default {
  'GET /v1/meetings/status': ({ world }) => {
    const { on, calendar, joins } = meetingsOf(world)
    if (on === null) throw new Refused(404, 'meetings_disabled', 'meetings are off on this server')
    const reason = calendar === 'not_connected' || calendar === 'unavailable' ? `calendar_${calendar}` : joins ? null : 'bot_unconfigured'
    return { enabled: on, bot: { available: !reason, reason } }
  },
  'GET /v1/meetings/settings': ({ world }) => settings(world),
  'PUT /v1/meetings/settings': ({ world, body }) => (Object.assign(meetingsOf(world).settings, body), settings(world)),
  'GET /v1/meetings/calendar': ({ world }) => {
    const { calendar, events, meetings } = on(world)
    if (calendar === 'failed') throw new Refused(502, 'meetings_calendar_failed', "Google Calendar didn't answer")
    if (calendar === 'not_connected') throw new Refused(409, 'meetings_calendar_not_connected', 'connect Google Calendar first')
    if (calendar === 'unavailable') throw new Refused(403, 'meetings_calendar_unavailable', 'your organization has not made Google Calendar available')
    return { entries: events.map((entry) => ({ ...entry, meeting: meetings.find(({ id }) => id === entry.meeting) ?? null })) }
  },
  'POST /v1/meetings': ({ world, body }) => {
    const { title, calendar, series } = body as { title: string; calendar: { eventId: string; seriesKey: string | null; startsAt: string; endsAt: string }; series?: boolean }
    const state = on(world)
    if (Date.parse(calendar.endsAt) <= Date.parse(timeIn(world))) throw new Refused(409, 'meeting_event_over', 'the event is over')
    const made = meeting(`mtg_new${state.meetings.length}`, title, (Date.parse(calendar.startsAt) - START) / 60_000, { state: 'scheduled', endReason: null, calendar })
    state.meetings.unshift(made)
    state.events.find((entry) => entry.calendar.eventId === calendar.eventId)!.meeting = made.id
    if (series) state.series.push({ seriesKey: calendar.seriesKey, title, autoStart: true, sendToMembers: true, alwaysSendTo: [], slackChannel: null })
    return { ...made, created: true }
  },
  'GET /v1/meetings': ({ world, query }) => {
    const all = on(world).meetings
    const from = all.findIndex(({ id }) => id === query.get('after')) + 1
    return { meetings: all.slice(from, from + PAGE), next: all.length > from + PAGE ? all[from + PAGE - 1]!.id : null }
  },
  'GET /v1/meetings/series': ({ world }) => ({ series: on(world).series }),
  'PUT /v1/meetings/series/:key': ({ world, params, body }) => {
    const { series } = on(world)
    const found = series.find(({ seriesKey }) => seriesKey === params.key)
    if (found) return Object.assign(found, body)
    series.push({ seriesKey: params.key, ...(body as Json) })
    return series.at(-1)
  },
  'GET /v1/meetings/:id': (request) => {
    const found = one(request)
    const after = Number(request.query.get('after') ?? -1)
    const rest = found.turns.filter(({ seq }) => (seq as number) > after)
    return { ...found, turns: rest.slice(0, TURNS), nextAfter: rest.length > TURNS ? rest[TURNS - 1]!.seq : null }
  },
  'DELETE /v1/meetings/:id': (request) => {
    const found = one(request)
    if (!found.mine && role(request.world) === 'member') throw new Refused(403, 'meeting_recorder_only', 'only the recorder or an admin deletes a meeting')
    const { meetings } = on(request.world)
    meetings.splice(meetings.indexOf(found), 1)
    return {}
  },
  'POST /v1/meetings/:id/pause': control(['recording'], () => ({ state: 'paused' })),
  'POST /v1/meetings/:id/resume': control(['paused'], () => ({ state: 'recording' })),
  'POST /v1/meetings/:id/remove': control(['scheduled', 'joining', 'recording', 'paused'], (state) => (state === 'scheduled' || state === 'joining' ? { state: 'missed', missReason: 'removed' } : { state: 'summarizing', endReason: 'removed' })),
  'POST /v1/meetings/:id/retry': (request) => {
    const found = recorder(request)
    if (found.state !== 'failed') throw conflict()
    return Object.assign(found, { state: 'summarizing', failure: null })
  },
  'PATCH /v1/meetings/:id/action-items/:item': (request) => {
    const found = one(request)
    const item = found.actionItems.find(({ id }) => id === request.params.item)
    if (!item) throw new Refused(404, 'meeting_not_found', 'no such action item')
    if (!found.mine && item.ownerUserId !== SAM.id) throw new Refused(403, 'meeting_recorder_only', 'only its owner or the recorder changes an item')
    return Object.assign(item, request.body)
  },
  'PUT /v1/meetings/:id/speakers/:channel/:label': (request) => {
    const { speakers } = recorder(request)
    const { channel, label } = request.params
    const now = { channel, label, guessed: false, ...(request.body as Json) }
    const found = speakers.find((each) => each.channel === channel && each.label === label)
    if (found) return Object.assign(found, now)
    speakers.push(now)
    return now
  },
  'GET /v1/meetings/:id/recipients': (request) => ({ state: recorder(request).state, ...(on(request.world).recipients[request.params.id!] ?? { recipients: [], confirmedAt: null }) }),
  'PUT /v1/meetings/:id/recipients': (request) => {
    recorder(request)
    const { emails } = request.body as { emails: string[] }
    const found = on(request.world).recipients[request.params.id!]!
    if (emails.some((email) => !found.recipients.some((each) => each.email === email))) throw new Refused(400, 'meeting_recipient_not_proposed', 'an address is not proposed')
    for (const each of found.recipients) each.confirmed = emails.includes(each.email as string)
    return Object.assign(found, { confirmedAt: timeIn(request.world) })
  },
  'POST /v1/meetings/:id/public-link': (request) => {
    const token = 'made-up-link-of-a-meeting-000001'
    Object.assign(recorder(request), { publicLinkAt: timeIn(request.world) })
    return { token, path: `/m/${token}`, createdAt: timeIn(request.world) }
  },
  'DELETE /v1/meetings/:id/public-link': (request) => (Object.assign(recorder(request), { publicLinkAt: null }), {}),
} satisfies Routes
export { KIM }
