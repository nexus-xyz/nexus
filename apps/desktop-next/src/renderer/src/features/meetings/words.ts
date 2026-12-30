import type { ActionItem, Asked, CalendarEntry, CannotAdd, ItemState, Meeting, MeetingDetail, MeetingState, MissReason, Series, Speaker, Turn } from '@shared/rest/meetings'

// What the pages of meetings say, and what each state offers. Gateway checks each press again.

export type Tone = 'good' | 'waiting' | 'bad' | 'quiet'

export function stateOf(state: MeetingState, bot: boolean): { word: string; tone: Tone } {
  switch (state) {
    case 'scheduled':
      return { word: 'Scheduled', tone: 'quiet' }
    case 'joining':
      return { word: 'Joining', tone: 'waiting' }
    case 'recording':
      return { word: bot ? 'In the call' : 'Taking notes', tone: 'good' }
    case 'paused':
      return { word: 'Paused', tone: 'waiting' }
    case 'ended':
    case 'summarizing':
      return { word: 'Writing notes', tone: 'waiting' }
    case 'ready':
    case 'delivered':
      return { word: 'Notes ready', tone: 'good' }
    case 'failed':
      return { word: 'Failed', tone: 'bad' }
    case 'missed':
      return { word: 'Missed', tone: 'bad' }
    case 'discarded':
      return { word: 'Deleted', tone: 'quiet' }
  }
}

export const hasNotes = (state: MeetingState) => state === 'ready' || state === 'delivered'
export const waits = (state: MeetingState) => state === 'scheduled' || state === 'joining'
const inCall = (state: MeetingState) => state === 'recording' || state === 'paused'

/** How soon the meeting is read again, in ms: words come every few seconds in a call, and nothing after the notes. */
export function readsAgain(state: MeetingState | undefined): number | false {
  if (state === 'scheduled') return 30_000
  return state && (state === 'joining' || inCall(state) || state === 'ended' || state === 'summarizing') ? 5_000 : false
}

const MISSED: Record<MissReason, string> = {
  declined: "The host didn't let Nexus in. It won't try again unless somebody adds it.",
  not_admitted: 'Nobody let Nexus in within 10 minutes.',
  join_failed: "Nexus couldn't join the call.",
  guests_not_allowed: 'Outside guests were invited, and Nexus joins internal meetings only.',
  removed: 'Nexus was removed before the call.',
}
const LEFT: Record<string, string> = {
  removed: 'Nexus was removed from the call. The notes cover the part before.',
  guests_joined: 'Nexus left when an outside guest joined. The notes cover the part before.',
  max_length: 'Nexus left at the 8-hour limit.',
}
const FAILED: Record<string, string> = {
  summary_failed: "Nexus couldn't write the notes after 3 tries.",
  no_transcript: 'Nothing was said that could be summarized.',
  transcript_unavailable: "Nexus couldn't read the transcript of the call.",
}

/** What the person should know about how the meeting is, or was. */
export function linesOf(m: Meeting): { text: string; bad?: boolean }[] {
  const lines: { text: string; bad?: boolean }[] = []
  switch (m.state) {
    case 'joining':
      lines.push({ text: 'Nexus is joining. The host may need to let it in.' })
      break
    case 'recording':
      if (m.bot && m.guests) lines.push({ text: "Outside guests are in the call, so Nexus doesn't answer in the chat." })
      break
    case 'paused':
      lines.push({ text: "What's said now stays out of the notes." })
      break
    case 'missed':
      lines.push({ text: MISSED[m.missed ?? 'join_failed'], bad: true })
      break
    case 'failed':
      lines.push({ text: FAILED[m.failure] ?? "Nexus couldn't write the notes.", bad: true })
      break
  }
  const left = m.bot && m.state !== 'missed' && LEFT[m.endReason]
  if (left) lines.push({ text: left })
  if (m.partial) lines.push({ text: 'The recording stopped early, so these notes are partial.' })
  return lines
}

export type Control = 'pause' | 'resume' | 'remove'
/** The person who added Nexus and each member who was invited may do these. An admin alone may not. */
export function controlsOf(m: Meeting, self: string): Control[] {
  if (!m.mine && !(self && m.attendees.some(({ userId }) => userId === self))) return []
  const remove: Control[] = m.bot ? ['remove'] : []
  if (waits(m.state)) return remove
  if (m.state === 'recording') return ['pause', ...remove]
  return m.state === 'paused' ? ['resume', ...remove] : []
}

export const removeHint = (state: MeetingState) => (waits(state) ? "Nexus won't join. You can add it again." : 'Nexus leaves the call. The notes cover the part before.')

export const CANNOT_ADD: Record<CannotAdd, string> = {
  no_meet_link: 'No Google Meet link',
  guests_not_allowed: "Outside guests aren't allowed",
  over: 'Ended',
  meetings_off: 'Meetings are off',
}

const DAY = 86_400_000
/** Seven days back and seven ahead: the most that one read answers. */
export const windowOf = (now: number) => ({ from: new Date(now - 7 * DAY).toISOString(), to: new Date(now + 7 * DAY).toISOString() })
/** What is still to come or goes on, soonest first, and what is over, latest first. */
export function split(entries: readonly CalendarEntry[], now: number): { upcoming: CalendarEntry[]; past: CalendarEntry[] } {
  const start = ({ event }: CalendarEntry) => Date.parse(event.startsAt)
  const over = ({ event }: CalendarEntry) => Date.parse(event.endsAt) <= now
  return { upcoming: entries.filter((e) => !over(e)).sort((a, b) => start(a) - start(b)), past: entries.filter(over).sort((a, b) => start(b) - start(a)) }
}
/** Nexus can be added to it: also once more, after it missed the call. */
export const addable = ({ canAdd, meeting }: CalendarEntry) => canAdd && (!meeting || meeting.state === 'missed')

const many = (count: number, one: string, more = `${one}s`) => `${count} ${count === 1 ? one : more}`
export const guestsOf = ({ attendees, oneOnOne, outside }: CalendarEntry) => [oneOnOne ? 'One-on-one' : many(attendees, 'attendee'), outside > 0 && many(outside, 'outside guest')].filter(Boolean).join(', ')
export const attendeesOf = ({ attendees }: Meeting) => many(attendees.length, 'attendee')

const at = new Intl.DateTimeFormat('en-US', { weekday: 'short', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })
/** "Tue, Dec 30, 2:00 – 2:30 PM". */
export const spanOf = (from: string, to: string) => at.formatRange(new Date(from), new Date(to))
export const momentOf = (time: string) => at.format(new Date(time))
/** The time from the start: "4:05", or "1:02:09" past an hour. */
export function clockOf(ms: number): string {
  const all = Math.max(0, Math.floor(ms / 1000))
  const two = (n: number) => String(n).padStart(2, '0')
  const [hours, minutes] = [Math.floor(all / 3600), Math.floor((all % 3600) / 60)]
  return hours ? `${hours}:${two(minutes)}:${two(all % 60)}` : `${minutes}:${two(all % 60)}`
}

export const ITEM_WORD: Record<ItemState, string> = { open: '', started: 'Started', done: 'Done', dismissed: 'Dismissed' }
/** The person who recorded it, and whose item it is. One with no owner belongs to who recorded it. */
export const mayChange = (m: Meeting, item: ActionItem, self: string) => m.mine || (!!self && item.ownerId === self)
export function ownerOf(m: Meeting, item: ActionItem): string {
  if (!item.ownerEmail) return 'Unassigned'
  return m.attendees.find(({ email }) => email.toLowerCase() === item.ownerEmail.toLowerCase())?.name || item.ownerEmail
}
/** What Nexus is asked when an item starts: the words that its service has for it. */
export const askFor = (title: string, { text }: ActionItem) =>
  [`A follow-up from the meeting "${title}": ${text}`, 'Draft this for me. If it is code work, set up a session for it. Otherwise, draft the reply or message it needs.', 'Show me the draft first: send or start nothing until I confirm.'].join('\n')

/** Why Nexus gave no answer in the call. */
export function unanswered({ state, reason }: Asked): string | undefined {
  if (state === 'answered') return undefined
  if (state === 'pending') return 'Waiting for the answer'
  if (state === 'expired') return 'Not answered in time'
  if (reason === 'guests_present') return 'Not answered: outside guests were in the call'
  return reason === 'chat_answers_off' ? 'Not answered: answers in the chat are off' : "Nexus couldn't answer"
}

const keyOf = (channel: string, label: string) => `${channel}:${label}`
/** Each voice once: those with a name, then any that a turn has besides. */
export function voicesOf(speakers: readonly Speaker[], turns: readonly Turn[]): Speaker[] {
  const all = new Map(speakers.map((one) => [keyOf(one.channel, one.label), one]))
  for (const { channel, speaker } of turns) if (!all.has(keyOf(channel, speaker))) all.set(keyOf(channel, speaker), { channel, label: speaker, name: '', guessed: false })
  return [...all.values()]
}
export const voiceName = ({ name, label }: Speaker) => name || `Speaker ${label}`
export const nameIn = (voices: readonly Speaker[], { channel, speaker }: Turn) => voiceName(voices.find((one) => one.channel === channel && one.label === speaker) ?? { channel, label: speaker, name: '', guessed: false })

/** Those with settings of their own, then each that a listed meeting belongs to, with what the server has for one that nobody changed. */
export function seriesIn(saved: readonly Series[], meetings: readonly Meeting[]): Series[] {
  const all = new Map(saved.map((one) => [one.key, one]))
  for (const { seriesKey, title } of meetings) {
    const known = all.get(seriesKey)
    if (seriesKey && !known) all.set(seriesKey, { key: seriesKey, title, autoStart: false, sendToMembers: true, alwaysSendTo: [], slackChannel: '' })
    else if (known && !known.title) all.set(seriesKey, { ...known, title })
  }
  return [...all.values()]
}
export const isChannelId = (text: string) => /^[CGD][A-Z0-9]{6,}$/.test(text)
export const mayDelete = (m: MeetingDetail, role: string) => m.mine || role === 'owner' || role === 'admin'
