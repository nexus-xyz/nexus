import { defineLater } from './api'

// Meetings: Nexus joins the person's Google Meet calls and writes the notes. Gateway keeps them, text only, and checks
// for each call what this person may do: `/v1/meetings*`.

export const STATES = ['scheduled', 'joining', 'recording', 'paused', 'ended', 'summarizing', 'ready', 'delivered', 'failed', 'missed', 'discarded'] as const
export type MeetingState = (typeof STATES)[number]
export const MISSED = ['declined', 'not_admitted', 'join_failed', 'guests_not_allowed', 'removed'] as const
export type MissReason = (typeof MISSED)[number]
export const CANNOT_ADD = ['no_meet_link', 'guests_not_allowed', 'over', 'meetings_off'] as const
export type CannotAdd = (typeof CANNOT_ADD)[number]
export const ITEM_STATES = ['open', 'started', 'done', 'dismissed'] as const
export type ItemState = (typeof ITEM_STATES)[number]

export interface MeetingsStatus {
  enabled: boolean
  /** Why Nexus cannot join a call of this person now. Undefined: it can. */
  blocked?: 'calendar_unavailable' | 'calendar_not_connected' | 'bot_unconfigured'
}
/** An event of the calendar, as it goes back to Gateway. */
export interface CalendarEvent {
  connector: string
  eventId: string
  /** One key for each event of a recurring one. */
  seriesKey: string | null
  startsAt: string
  endsAt: string
  meetingUrl: string | null
}
export interface CalendarEntry {
  event: CalendarEvent
  title: string
  attendees: number
  oneOnOne: boolean
  outside: number
  meeting?: { id: string; state: MeetingState; by: Person }
  canAdd: boolean
  cannotAdd?: CannotAdd
}
/** `needs`: there is no calendar to read before the person, or an admin, does something. */
export type Calendar = { entries: CalendarEntry[] } | { needs: 'connect' | 'admin' }

export interface Person {
  userId: string
  name: string
}
export interface Attendee {
  email: string
  name: string
  /** Empty for somebody outside the organization. */
  userId: string
}
export interface Meeting {
  id: string
  title: string
  state: MeetingState
  /** Nexus is in the call. False: an app on somebody's computer listened. */
  bot: boolean
  /** Who recorded it, or added Nexus. */
  by: Person
  mine: boolean
  seriesKey: string
  attendees: Attendee[]
  /** For one to come, when the event starts. */
  startedAt: string
  endReason: string
  /** The listening stopped early. */
  partial: boolean
  failure: string
  missed?: MissReason
  guests: boolean
  /** When the public link that works now was made. */
  linkAt: string
}
export interface MeetingPage {
  meetings: Meeting[]
  next?: string
}
export interface Speaker {
  channel: string
  label: string
  name: string
  /** Nexus guessed the name from what was said. */
  guessed: boolean
}
export interface Turn {
  seq: number
  channel: string
  speaker: string
  startMs: number
  text: string
}
export interface ActionItem {
  id: string
  text: string
  ownerEmail: string
  ownerId: string
  state: ItemState
}
export interface Asked {
  id: string
  by: string
  text: string
  state: 'pending' | 'answered' | 'refused' | 'expired'
  reason: string
  answer: string
}
export interface MeetingDetail extends Meeting {
  summary?: { bullets: string[]; decisions: string[] }
  items: ActionItem[]
  asked: Asked[]
  speakers: Speaker[]
  turns: Turn[]
  /** The number that the next part of the transcript comes after. */
  next?: number
}
/** Somebody outside the organization who may get the notes by email. */
export interface Recipient {
  email: string
  name: string
  /** From the list of the recurring meeting, not an attendee. */
  always: boolean
  confirmed: boolean
  sentAt: string
}
export interface Recipients {
  recipients: Recipient[]
  confirmedAt: string
}
export interface Series {
  key: string
  title: string
  /** Nexus joins each of its calls. */
  autoStart: boolean
  sendToMembers: boolean
  alwaysSendTo: string[]
  /** A channel's id, or empty. */
  slackChannel: string
}

declare module './api' {
  interface RestApi {
    /** Null: this server has no meetings. */
    'meetings.status': { params: void; result: MeetingsStatus | null }
    'meetings.calendar': { params: { from: string; to: string }; result: Calendar }
    /** `every`: each event of the recurring one, from now on. */
    'meetings.add': { params: { entry: CalendarEntry; every?: boolean }; result: void }
    'meetings.control': { params: { id: string; action: 'pause' | 'resume' | 'remove' | 'retry' }; result: void }
    'meetings.list': { params: { after?: string }; result: MeetingPage }
    /** Null: there is none, or it is not theirs to read. `after`: a later part of the transcript. */
    'meetings.get': { params: { id: string; after?: number }; result: MeetingDetail | null }
    'meetings.delete': { params: { id: string }; result: void }
    'meetings.changeItem': { params: { id: string; item: string; state?: ItemState; text?: string }; result: void }
    'meetings.nameSpeaker': { params: { id: string; channel: string; label: string; name: string }; result: void }
    'meetings.recipients': { params: { id: string }; result: Recipients }
    /** The whole list. Those who are not on it get nothing. */
    'meetings.confirm': { params: { id: string; emails: string[] }; result: void }
    /** The path of a new link, told once. The one before stops working. */
    'meetings.link': { params: { id: string }; result: { path: string } }
    'meetings.unlink': { params: { id: string }; result: void }
    'meetings.series': { params: void; result: Series[] }
    'meetings.setSeries': { params: { series: Series }; result: void }
  }
}

export default defineLater<'meetings'>(
  {
    'meetings.status': true,
    'meetings.calendar': true,
    'meetings.add': true,
    'meetings.control': true,
    'meetings.list': true,
    'meetings.get': true,
    'meetings.delete': true,
    'meetings.changeItem': true,
    'meetings.nameSpeaker': true,
    'meetings.recipients': true,
    'meetings.confirm': true,
    'meetings.link': true,
    'meetings.unlink': true,
    'meetings.series': true,
    'meetings.setSeries': true,
  },
  async () => (await import('./meetings/calls')).default,
)
