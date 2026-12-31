import type { CardSession, Run, RunPage } from '@shared/rest/bots'
import { dollarsOf, timeOfDay, timeWithSeconds } from '@/lib/format'
import { hoursMinutes, notStarted } from './runs'
import { eventTitle, sourceName } from './turns'

// The History tab: its pages, and the words of a row. A port of bot_runs.rs.

export const PAGE = 20
/** The most that Gateway sends at once. */
export const MOST = 100

export interface History {
  /** Every run held, the newest first. */
  runs: Run[]
  page: number
  cursor: boolean
  /** Where the runs after the last one start. */
  next?: string
  /** Without a cursor: Gateway's most was read, and it was full. */
  allRead: boolean
  capped: boolean
}

export const firstPage = ({ runs, next, cursor }: RunPage): History => ({ runs, page: 0, cursor, next, allRead: false, capped: false })

const more = (h: History) => (h.cursor ? h.next !== undefined : !h.allRead && h.runs.length >= PAGE)
export const canOlder = (h: History) => (h.page + 1) * PAGE < h.runs.length || more(h)
export const shownOf = (h: History) => h.runs.slice(h.page * PAGE, (h.page + 1) * PAGE)
/** Older runs may exist that this Gateway does not send. */
export const isCapped = (h: History) => !h.cursor && h.capped && !canOlder(h)
/** "21–40". */
export function rangeOf(h: History): string | undefined {
  const count = shownOf(h).length
  return count ? `${h.page * PAGE + 1}–${h.page * PAGE + count}` : undefined
}

/** What to read before the next older page can show. Undefined: it is held. */
export function askOlder(h: History): { limit: number; before?: string } | undefined {
  const full = (h.page + 2) * PAGE <= h.runs.length
  if (full || ((h.page + 1) * PAGE < h.runs.length && !more(h))) return undefined
  return h.cursor ? { limit: PAGE, before: h.next } : { limit: MOST }
}

export function takeOlder(h: History, answer: RunPage): History {
  const held = new Set(h.runs.map(({ id }) => id))
  const now: History = h.cursor ? { ...h, runs: [...h.runs, ...answer.runs.filter(({ id }) => !held.has(id))], next: answer.next } : { ...h, runs: answer.runs, allRead: true, capped: answer.runs.length >= MOST }
  return { ...now, page: (h.page + 1) * PAGE < now.runs.length ? h.page + 1 : h.page }
}

/** The newest runs again: they go on top of those held. With more new ones than a page, it starts over. */
export function takeHead(h: History, answer: RunPage): History {
  const last = answer.runs.at(-1)
  const joined = last ? h.runs.findIndex(({ id }) => id === last.id) : -1
  return joined >= 0 ? { ...h, runs: [...answer.runs, ...h.runs.slice(joined + 1)] } : firstPage(answer)
}

export type RunMark = 'running' | 'done' | 'failed' | 'queued' | 'you' | 'cancelled' | 'expired'
const MARKS: Record<Run['status'], [RunMark, string]> = {
  running: ['running', 'Running'],
  failed: ['failed', 'Failed'],
  queued: ['queued', 'Waiting to start'],
  needs_decision: ['you', 'Needs input'],
  cancelled: ['cancelled', 'Cancelled'],
  expired: ['expired', 'Expired'],
  done: ['done', 'Done'],
  unknown: ['done', 'Done'],
}
export const markOf = ({ status }: Run) => MARKS[status]

const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
/** "Today, 9:00 AM", "Yesterday, 6:21 PM", "Wed 16 Dec, 5:12 PM", with the year when it is another. */
export function whenOf(at: number | undefined, now: number): string {
  if (at === undefined) return ''
  const [day, today] = [new Date(at), new Date(now)]
  const time = timeOfDay(day.toISOString())
  const date = (one: Date) => Date.UTC(one.getFullYear(), one.getMonth(), one.getDate())
  const days = (date(today) - date(day)) / 86_400_000
  if (days === 0) return `Today, ${time}`
  if (days === 1) return `Yesterday, ${time}`
  const year = day.getFullYear() === today.getFullYear() ? '' : ` ${day.getFullYear()}`
  return `${DAYS[day.getDay()]} ${day.getDate()} ${MONTHS[day.getMonth()]}${year}, ${time}`
}
const clockOf = (at: number) => timeWithSeconds(new Date(at).toISOString())

const isService = (source: string): source is 'github' | 'slack' | 'linear' => source === 'github' || source === 'slack' || source === 'linear'
export interface Woke {
  icon: 'schedule' | 'github' | 'slack' | 'linear' | 'chat' | 'bot' | 'hand' | 'event'
  short: string
  full: string
}
/** What woke a run. `trigger`: the title of the trigger it names, while the bot still has it. */
export function wokeBy(run: Run, trigger?: string): Woke {
  const message = run.message?.trim() || undefined
  const quoted = message && `“${message}”`
  if (run.turn && run.turn.kind !== 'message' && run.turn.kind !== 'run_now') {
    const { source } = run.turn
    const short = eventTitle(run.turn, message) || trigger || sourceName(source)
    return { icon: source === 'time' ? 'schedule' : isService(source) ? source : source === 'bot' || source === 'worker' ? 'bot' : 'event', short, full: [sourceName(source), short].filter((word, at, all) => all.indexOf(word) === at).join(' · ') }
  }
  // Gateway starts a chat message's run as it does Run now: without a trigger, and with the message or its chat.
  const chat = !run.trigger && !!(message || run.chat)
  const source = (!run.source || run.source === 'manual') && chat ? 'chat' : (run.source ?? (run.trigger ? 'unknown' : 'manual'))
  switch (source) {
    case 'time':
      return { icon: 'schedule', short: trigger ?? 'Schedule', full: `Schedule · ${trigger ?? 'Schedule'}` }
    case 'github': {
      const short = message ?? trigger ?? 'A GitHub event'
      return { icon: 'github', short, full: `GitHub · ${short}` }
    }
    case 'mention':
    case 'chat':
      return { icon: 'chat', short: quoted ?? 'A message', full: `Message · ${quoted ?? 'A message'}` }
    case 'bot':
      return { icon: 'bot', short: 'Message from another bot', full: `Message from another bot${quoted ? ` · ${quoted}` : ''}` }
    case 'manual':
      return { icon: 'hand', short: 'Run now', full: 'Run now' }
    default: {
      const short = trigger ?? message ?? 'A trigger'
      return { icon: isService(source) ? source : 'event', short, full: short }
    }
  }
}

export interface Outcome {
  text: string
  tone: 'plain' | 'faint' | 'strong' | 'error'
  /** The details call it "Why", not "Outcome". */
  why: boolean
}
const REASONS: Record<string, string> = {
  waiting_for_computer: 'Waiting for your computer',
  no_plan: 'Waiting for your plan',
  plan_unsupported: 'No plan can run this agent in the cloud',
  plan_used_up: 'Your plan is used up',
  budget_limit: "You've reached your monthly limit",
  cloud_unavailable: "Cloud machines aren't available right now",
  start_failed: "Didn't start",
}
export function outcomeOf(run: Run): Outcome {
  const line = run.outcome?.trim() || undefined
  const reason = REASONS[run.reason?.code ?? '']
  const say = (text: string, tone: Outcome['tone'], why = false): Outcome => ({ text, tone, why })
  const stop = run.status === 'failed' || run.status === 'expired' ? notStarted(run) : undefined
  if (stop) return say(`${stop.title}. ${stop.detail}`, run.status === 'failed' ? 'error' : 'faint', true)
  switch (run.status) {
    case 'running':
      return say('Working…', 'faint')
    case 'queued':
      return reason ? say(reason, 'faint', true) : say('Waiting to start', 'faint')
    case 'failed':
      return say(reason ?? line ?? 'Stopped before it could answer', 'error', true)
    case 'needs_decision':
      return say(line ?? 'Needs your input', 'strong')
    case 'expired':
      return say(line ?? 'Stopped before it finished', 'faint', true)
    case 'cancelled':
      if (run.turn?.skipped) return say('Skipped', 'faint')
      return say(line ?? 'Cancelled', 'faint')
    default:
      if (run.turn?.quiet && !line) return say(run.turn.quietReason ?? 'Nothing to report', 'faint')
      return line ? say(line, 'plain') : say('Done', 'faint')
  }
}

/** "40 s", "3 min", "1 h 5 min", and "—" before it starts. */
export function tookOf({ status, startedAt, endedAt }: Run, now: number): string {
  const end = endedAt ?? (status === 'running' ? now : undefined)
  if (startedAt === undefined || end === undefined) return '—'
  const ms = Math.max(0, end - startedAt)
  return ms < 60_000 ? `${Math.floor(ms / 1000)} s` : hoursMinutes(ms)
}
export const costOf = (micros: number) => (micros <= 0 ? '—' : dollarsOf(micros / 1e6))

/** "Queued 11:02:01 · Started 11:02:06 · Ended 11:04:12 · Attempt 1 · $0.09" */
export function metaOf({ queuedAt, startedAt, endedAt, attempt, spendMicros }: Run): string {
  const times = Object.entries({ Queued: queuedAt, Started: startedAt, Ended: endedAt }).flatMap(([word, at]) => (at === undefined ? [] : [`${word} ${clockOf(at)}`]))
  return [...times, `Attempt ${Math.max(attempt, 1)}`, ...(spendMicros > 0 ? [costOf(spendMicros)] : [])].join(' · ')
}

type Session = CardSession & { title?: string }

export function sessionLabel(sessions: readonly Session[], at: number): string {
  const session = sessions[at]!
  const { role, attempt = 1, title } = session
  if (role === 'run') return attempt > 1 ? `Run · attempt ${attempt}` : 'Run'
  if (title) return title
  const untitled = sessions.filter((one) => one.role !== 'run' && !one.title)
  const label = sourceName('worker')
  return untitled.length > 1 ? `${label} ${untitled.indexOf(session) + 1}` : label
}
