import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import { type ActionItem, type Asked, type CalendarEntry, CANNOT_ADD, ITEM_STATES, type Meeting, type MeetingDetail, MISSED, type Person, type Recipient, type Series, type Speaker, STATES, type Turn } from '../meetings'
import { bool, list, num, obj, query, seg, str, strings } from '../read'

// A meeting with a state that this app does not know is left out: it would offer what the server then refuses.

const one = <T extends string>(all: readonly T[], value: unknown): T | undefined => all.find((each) => each === value)
const time = (value: unknown) => (Number.isNaN(Date.parse(str(value))) ? '' : str(value))
const person = (value: unknown): Person => ({ userId: str(obj(value).userId), name: str(obj(value).name) })

function meetingOf(value: unknown): Meeting | undefined {
  const m = obj(value)
  const state = one(STATES, m.state)
  const startedAt = time(m.state === 'scheduled' ? (m.scheduledFor ?? m.startedAt) : m.startedAt)
  if (!str(m.id) || !state || !startedAt) return undefined
  return {
    id: str(m.id),
    title: str(m.title),
    state,
    bot: m.source === 'bot',
    by: person(m.recorder),
    mine: bool(m.mine),
    seriesKey: str(obj(m.calendar).seriesKey),
    attendees: list(m.attendees).map((a) => ({ email: str(a.email), name: str(a.name), userId: str(a.userId) })),
    startedAt,
    endReason: str(m.endReason),
    partial: bool(m.partial),
    failure: str(m.failure),
    missed: one(MISSED, m.missReason),
    guests: bool(m.guestsPresent),
    linkAt: time(m.publicLinkAt),
  }
}

function entryOf(value: unknown): CalendarEntry[] {
  const e = obj(value)
  const c = obj(e.calendar)
  if (!str(c.eventId) || !str(c.connector) || !time(c.startsAt) || !time(c.endsAt)) return []
  const m = obj(e.meeting)
  const state = one(STATES, m.state)
  return [
    {
      event: { connector: str(c.connector), eventId: str(c.eventId), seriesKey: str(c.seriesKey) || null, startsAt: str(c.startsAt), endsAt: str(c.endsAt), meetingUrl: str(c.meetingUrl) || null },
      title: str(e.title),
      attendees: num(e.attendeeCount) ?? 0,
      oneOnOne: bool(e.oneOnOne),
      outside: num(e.outsideInvitees) ?? 0,
      meeting: str(m.id) && state ? { id: str(m.id), state, by: person(m.recorder) } : undefined,
      canAdd: bool(e.canAdd),
      cannotAdd: one(CANNOT_ADD, e.cannotAddReason),
    },
  ]
}

const itemOf = (value: Record<string, unknown>): ActionItem[] => {
  const state = one(ITEM_STATES, value.state)
  return str(value.id) && state ? [{ id: str(value.id), text: str(value.text), ownerEmail: str(value.ownerEmail), ownerId: str(value.ownerUserId), state }] : []
}
const askedOf = (participants: Record<string, unknown>[]) => (value: Record<string, unknown>): Asked[] => {
  const state = one(['pending', 'answered', 'refused', 'expired'] as const, value.state)
  const by = participants.find(({ label }) => label === value.askerLabel)
  return state ? [{ id: str(value.id), by: str(by?.displayName), text: str(value.text), state, reason: str(value.reason), answer: str(value.answer) }] : []
}
const speakerOf = (value: Record<string, unknown>): Speaker => ({ channel: str(value.channel), label: str(value.label), name: str(value.name), guessed: bool(value.guessed) })
const turnOf = (value: Record<string, unknown>): Turn => ({ seq: num(value.seq) ?? 0, channel: str(value.channel), speaker: str(value.speaker), startMs: num(value.startMs) ?? 0, text: str(value.text) })

function detailOf(value: unknown): MeetingDetail {
  const meeting = meetingOf(value)
  if (!meeting) throw new Error('This meeting could not be read. Update Nexus, then try again.')
  const m = obj(value)
  const participants = list(m.participants)
  const speakers = list(m.speakers).map(speakerOf)
  // In a call, a voice is that of a participant, whose name the call shows.
  for (const { label, displayName } of participants) {
    const known = speakers.find((one) => one.channel === 'call' && one.label === label)
    if (known) known.name ||= str(displayName)
    else if (m.source === 'bot' && str(displayName) && list(m.turns).some((turn) => turn.speaker === label)) speakers.push({ channel: 'call', label: str(label), name: str(displayName), guessed: false })
  }
  const summary = m.summary ? obj(m.summary) : undefined
  return {
    ...meeting,
    summary: summary && { bullets: strings(summary.bullets), decisions: strings(summary.decisions) },
    items: list(m.actionItems).flatMap(itemOf),
    asked: list(m.asks).flatMap(askedOf(participants)),
    speakers,
    turns: list(m.turns).map(turnOf),
    next: num(m.nextAfter),
  }
}

const recipientOf = (value: Record<string, unknown>): Recipient => ({ email: str(value.email), name: str(value.name), always: value.source === 'series', confirmed: bool(value.confirmed), sentAt: time(value.deliveredAt) })
const seriesOf = (value: Record<string, unknown>): Series => ({ key: str(value.seriesKey), title: str(value.title), autoStart: bool(value.autoStart), sendToMembers: bool(value.sendToMembers), alwaysSendTo: strings(value.alwaysSendTo), slackChannel: str(value.slackChannel) })

/** What a refusal says that a person can act on. Any other keeps the server's words. */
const WORDS: Record<string, string> = {
  meetings_policy_off: 'Your organization has turned meetings off.',
  meetings_guests_not_allowed: 'Nexus joins internal meetings only, and somebody from outside is invited.',
  meetings_calendar_unavailable: 'Your organization does not allow Google Calendar.',
  meetings_calendar_not_connected: 'Connect Google Calendar first.',
  meetings_bot_unconfigured: "Nexus can't join calls on this server.",
  meeting_event_over: 'This event is over.',
  meeting_recorder_only: 'Only the person who added Nexus can do this.',
  meeting_state_conflict: 'The meeting changed in the meantime.',
  meeting_not_found: 'This meeting was deleted.',
  meeting_notes_not_ready: 'The notes are not ready yet.',
  meeting_recipient_not_proposed: 'The list of recipients changed. Look at it again.',
}
const plain = (error: unknown): never => {
  const words = error instanceof GatewayError && WORDS[error.code ?? '']
  throw words ? new Error(words, { cause: error }) : error
}
const is = (error: unknown, status: number, code?: string): boolean => error instanceof GatewayError && error.status === status && (!code || error.code === code)
const at = (id: string, more = '') => `/v1/meetings/${seg(id)}${more}`

export default defineRest<'meetings'>({
  'meetings.status': async (_, rest) => {
    try {
      const status = obj(await rest.get('/v1/meetings/status'))
      return { enabled: bool(status.enabled), blocked: one(['calendar_unavailable', 'calendar_not_connected', 'bot_unconfigured'] as const, obj(status.bot).reason) }
    } catch (error) {
      // Off on this server, or a sign-in that is no person's.
      if (is(error, 404) || is(error, 403) || is(error, 503, 'meetings_disabled')) return null
      throw error
    }
  },
  'meetings.calendar': async ({ from, to }, rest) => {
    try {
      return { entries: list(await rest.get(`/v1/meetings/calendar${query({ from, to })}`), 'entries').flatMap(entryOf) }
    } catch (error) {
      if (is(error, 409, 'meetings_calendar_not_connected')) return { needs: 'connect' }
      if (is(error, 403, 'meetings_calendar_unavailable')) return { needs: 'admin' }
      return plain(error)
    }
  },
  'meetings.add': async ({ entry, every }, rest) => void (await rest.post('/v1/meetings', { title: entry.title, source: 'bot', calendar: entry.event, ...(every && { series: true }) }).catch(plain)),
  'meetings.control': async ({ id, action }, rest) => void (await rest.post(at(id, `/${action}`), {}).catch(plain)),
  'meetings.list': async ({ after }, rest) => {
    const page = await rest.get(`/v1/meetings${query({ after })}`).catch(plain)
    return { meetings: list(page, 'meetings').flatMap((m) => meetingOf(m) ?? []), next: str(obj(page).next) || undefined }
  },
  'meetings.get': ({ id, after }, rest) =>
    rest.get(at(id, query({ after }))).then(detailOf, (error: unknown) => (is(error, 404) ? null : plain(error))),
  'meetings.delete': async ({ id }, rest) => void (await rest.delete(at(id)).catch(plain)),
  'meetings.changeItem': async ({ id, item, state, text }, rest) => void (await rest.patch(at(id, `/action-items/${seg(item)}`), { ...(state && { state }), ...(text && { text }) }).catch(plain)),
  'meetings.nameSpeaker': async ({ id, channel, label, name }, rest) => void (await rest.put(at(id, `/speakers/${seg(channel)}/${seg(label)}`), { name }).catch(plain)),
  'meetings.recipients': async ({ id }, rest) => {
    const answer = obj(await rest.get(at(id, '/recipients')).catch(plain))
    return { recipients: list(answer.recipients).map(recipientOf).filter(({ email }) => email), confirmedAt: time(answer.confirmedAt) }
  },
  'meetings.confirm': async ({ id, emails }, rest) => void (await rest.put(at(id, '/recipients'), { emails }).catch(plain)),
  'meetings.link': async ({ id }, rest) => {
    const path = str(obj(await rest.post(at(id, '/public-link'), {}).catch(plain)).path)
    if (!/^\/m\/[\w-]{32}$/.test(path)) throw new Error('The server sent no link. Try again.')
    return { path }
  },
  'meetings.unlink': async ({ id }, rest) => void (await rest.delete(at(id, '/public-link')).catch(plain)),
  'meetings.series': async (_, rest) => list(await rest.get('/v1/meetings/series').catch(plain), 'series').map(seriesOf).filter(({ key }) => key),
  'meetings.setSeries': async ({ series: { key, title, autoStart, sendToMembers, alwaysSendTo, slackChannel } }, rest) =>
    void (await rest.put(`/v1/meetings/series/${seg(key)}`, { title: title || null, autoStart, sendToMembers, alwaysSendTo, slackChannel: slackChannel || null }).catch(plain)),
})
