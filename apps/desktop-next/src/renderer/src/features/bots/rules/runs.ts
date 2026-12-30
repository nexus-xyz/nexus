import type { Bot, Conversation, Run, RunReason } from '@shared/rest/bots'
import { duration, timeOfDay } from '@/lib/format'
import { pausedByHand, SLOW_START_MS } from './bots'
import { planName } from './pays'
import { rankOf } from './turns'

// Where each message of a bot's chat stands, and the one line under its run. A port of bots_run_state.rs,
// bot_run_stops.rs, bots_compose.rs and closed_line.rs.

/** Gateway ends a run that waited longer: its message is out of date. */
const MAX_WAIT_MS = 6 * 60 * 60_000
export const MESSAGE_MAX = 4000

export type Act = 'take-back' | 'send-again' | 'switch-account' | 'connect'
export interface Note {
  /** It ended without an answer. */
  trouble: boolean
  title: string
  detail?: string
  act?: Act
}
export type Line = { kind: 'none' | 'starting' | 'working' } | ({ kind: 'note' } & Note)
/** `queue`: it waits over the message box. `gone`: the person took it back. */
export interface Standing {
  place: 'queue' | 'chat' | 'gone'
  line: Line
}

export const live = ({ status }: Pick<Run, 'status'>) => status === 'queued' || status === 'running'
/** A quota pause stops new triggers only. */
const held = (bot: Bot) => bot.paused && bot.pausedReason !== 'quota'

/** "4 min", "1 h 5 min". */
export function hoursMinutes(ms: number): string {
  const minutes = Math.floor(ms / 60_000)
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60]
  return hours === 0 ? `${minutes} min` : rest ? `${hours} h ${rest} min` : `${hours} h`
}
const clockAt = (ms: number) => timeOfDay(new Date(ms).toISOString())

const CAUSES: Record<string, string> = {
  plan_login_reconnect: 'Reconnect your ChatGPT plan in Settings and authorize it in bot billing.',
  plan_login_own_cloud: 'ChatGPT plans require Nexus Cloud.',
  plan_logins_off: 'ChatGPT plans are unavailable for cloud sessions.',
  agent_subscriptions_off: 'Your organization has disabled personal plans.',
  cloud_capacity: 'No cloud machine was free.',
  cloud_busy: 'The cloud was busy starting machines.',
  cloud_provider_error: 'The cloud provider failed.',
  cloud_trial_limit: 'The Free plan runs one cloud machine at a time, and another one was running. Put that one to sleep, or upgrade in Billing to run more.',
  cloud_trial_busy: 'Free cloud machines were all in use. Try again in a few minutes, or upgrade in Billing to skip the wait.',
  cloud_machine_limit: 'You reached the limit on cloud machines. Delete one you no longer use.',
  cloud_daily_starts: "The day's limit on cloud machine starts was reached. Starts open again at 00:00 UTC.",
  session_failed: 'The session failed before the run started.',
  session_stopped: 'The session stopped before the run started.',
  session_not_ready: 'The session took too long to start the run.',
  session_not_created: 'The session took too long to start.',
}

/** Why a run did not start. Undefined: it started, or it ended for another reason. */
export function notStarted(run: Run): { title: string; detail: string } | undefined {
  const tries = Math.max(run.attempt, 1)
  const tried = tries === 1 ? 'It tried once.' : `It tried ${tries} times.`
  if (run.reason?.code === 'cloud_unavailable') return { title: "It couldn't start", detail: "Cloud machines aren't available right now." }
  const title = "It didn't start"
  if (run.reason?.code === 'start_failed') return { title, detail: `${(Object.hasOwn(CAUSES, run.reason.errorCode ?? '') && CAUSES[run.reason.errorCode!]) || "The cloud machine didn't start."} ${tried}` }
  if (run.status !== 'expired' || run.startedAt !== undefined) return undefined
  return { title, detail: run.attempt === 0 ? 'It waited more than 6 hours.' : tried }
}

function waitsFor(reason: RunReason | undefined, agent: string): Note | undefined {
  const plan = planName(agent)
  switch (reason?.code) {
    case 'plan_used_up':
      return { trouble: false, title: `Your ${plan} is used up${reason.until === undefined ? '' : ` until ${clockAt(reason.until)}`}`, detail: 'The run starts then. To start it now, change billing.', act: 'switch-account' }
    case 'no_plan':
      return { trouble: false, title: `Waiting for your ${plan}`, detail: agent === 'codex' ? 'Connect it for cloud sessions in Settings, or change billing.' : 'Connect it and keep the desktop app open, or change billing.', act: 'connect' }
    case 'plan_unsupported':
      if (agent === 'codex') return { trouble: false, title: 'Check your ChatGPT plan', detail: 'Authorize your current cloud login in bot billing, or change who pays.', act: 'switch-account' }
      return { trouble: false, title: 'No plan can run this agent in the cloud', detail: 'Pick another agent, or who pays.', act: 'switch-account' }
    case 'waiting_for_computer':
      return { trouble: false, title: 'Waiting for your computer' }
  }
}

/** Only the person's own limit is theirs to read. */
function budgetLimit({ level, limitMicros }: RunReason): Note {
  const own = limitMicros !== undefined && (!level || level === 'person')
  const usd = (limitMicros ?? 0) / 1e6
  return { trouble: true, title: "You've reached your monthly limit", detail: own ? `Your limit is $${Number.isInteger(usd) ? usd : usd.toFixed(2)} a month.` : 'A Nexus budget blocked this run.', act: 'switch-account' }
}

function ended(run: Run, outcome: string | undefined): Note {
  const act = run.message === undefined ? undefined : 'send-again'
  const stop = notStarted(run)
  if (stop) return { trouble: true, ...stop, act }
  const { queuedAt, startedAt, endedAt } = run
  if (startedAt !== undefined && queuedAt !== undefined && startedAt - queuedAt > MAX_WAIT_MS) return { trouble: true, title: "It didn't start", detail: 'It waited more than 6 hours.', act }
  const worked = startedAt !== undefined && endedAt !== undefined && endedAt >= startedAt ? `After ${duration(endedAt - startedAt)}.` : undefined
  return { trouble: true, title: 'It stopped before it could answer', detail: outcome ?? worked, act }
}

/** A bot does one thing at a time: the oldest first, and in a conversation in the order of `rankOf`. `runs`: the newest first. */
function isNext(run: Run, runs: readonly Run[]) {
  if (runs.some(({ status }) => status === 'running')) return false
  const [first] = runs.filter(({ status }) => status === 'queued').reverse().sort((a, b) => rankOf(a) - rankOf(b))
  return (first ?? run).id === run.id
}

/** A turn of a conversation that nobody can be sure of. */
function doubt({ turn, reason, message }: Run): Note | undefined {
  if (!turn) return undefined
  if (turn.state === 'stopped_uncertain') return { trouble: true, title: "Nexus couldn't confirm that this stopped", detail: 'Part of it may have run.' }
  if (reason?.code === 'delivery_uncertain') return { trouble: true, title: "Nexus can't tell if the bot got this message", detail: 'Send it again if you still need it.', act: message === undefined ? undefined : 'send-again' }
  if (reason?.code === 'history_off') return { trouble: true, title: "This couldn't finish: cloud history was turned off" }
}

function starting(run: Run, runs: readonly Run[], now: number): Line {
  // From when it was sent, or from the end of the run before it.
  const due = Math.max(run.queuedAt ?? -Infinity, ...runs.map(({ endedAt }) => endedAt ?? -Infinity))
  const waited = Number.isFinite(due) ? now - due : 0
  if (waited < SLOW_START_MS) return { kind: 'starting' }
  return { kind: 'note', trouble: false, title: `Not started yet · ${hoursMinutes(waited)}`, detail: "It stays in the queue. You don't need to send it again.", act: 'take-back' }
}

/** `read`: its steps show in the chat, so its outcome line would say the answer twice. `talk`: the bot keeps one conversation. */
export function stand(bot: Bot, run: Run, runs: readonly Run[], read: boolean, now: number, talk?: Conversation): Standing {
  const outcome = read ? undefined : run.outcome
  const chat = (line: Line): Standing => ({ place: 'chat', line })
  const note = (one: Note) => chat({ kind: 'note', ...one })
  const unsure = doubt(run)
  if (unsure) return note(unsure)
  // The chat keeps an event that the person skipped, with a faint line.
  if (run.turn?.skipped) return chat({ kind: 'none' })
  switch (run.status) {
    case 'queued': {
      if (held(bot) || !isNext(run, runs)) return { place: 'queue', line: { kind: 'none' } }
      const waits = waitsFor(run.reason, bot.agent)
      if (waits) return note(waits)
      const line = starting(run, runs, now)
      // That computer can stay off for hours, so a late one can still be cancelled.
      return talk?.needsSignIn && run.turn ? note({ trouble: false, title: 'Waiting for your computer', act: line.kind === 'note' ? line.act : undefined }) : chat(line)
    }
    case 'running':
      return chat({ kind: 'working' })
    case 'failed':
    case 'expired':
      return note(run.reason?.code === 'budget_limit' ? budgetLimit(run.reason) : ended(run, outcome))
    case 'needs_decision':
      return note({ trouble: false, title: 'Needs your input', detail: outcome })
    case 'cancelled':
      return run.startedAt === undefined ? { place: 'gone', line: { kind: 'none' } } : note({ trouble: false, title: 'It was cancelled', detail: outcome })
    default:
      return chat({ kind: 'none' })
  }
}

/** Over the messages that a pause holds. */
export const holdLine = (bot: Bot) => (held(bot) ? (pausedByHand(bot) ? 'The bot is paused. These start when you resume it.' : 'The bot is paused. These start when the pause ends.') : undefined)

/** Why Gateway takes no message now. */
export const refuses = (bot: Bot) => (held(bot) ? (pausedByHand(bot) ? 'The bot is paused. Resume it to send a message.' : 'The bot is paused. You can send messages again when the pause ends.') : undefined)

/** Why this text cannot go. */
export const badMessage = (text: string) => (!text.trim() ? 'Write a message first.' : [...text.trim()].length > MESSAGE_MAX ? 'That message is too long. Keep it to 4,000 characters.' : undefined)

/** What the person sent, the oldest first, each text once in its newest place. */
export function sentOf(runs: readonly Run[]): string[] {
  const texts = new Set(runs.flatMap(({ message, turn }) => (!turn || turn.kind === 'message' ? message?.trim() || [] : [])))
  return [...texts].reverse()
}

/** The session of its newest attempt. */
export const sessionOf = ({ sessions }: Run) =>
  sessions.filter(({ role }) => role === 'run').reduce<Run['sessions'][number] | undefined>((best, one) => (!best || (one.attempt ?? 0) >= (best.attempt ?? 0) ? one : best), undefined)?.id

/** `company`: the organization's name, for a company's bot. */
export function closedLine(why: 'refused' | 'history_off', company: string | undefined, alive: boolean): string {
  if (why === 'history_off') return `History is off on this bot's machine, so its steps ${alive ? 'are' : 'were'} not saved.`
  if (company) return `${company}'s bot did this run. Only its owner sees the steps.`
  return `You can't open this run's steps.${alive ? ' Its answer shows here when it ends.' : ''}`
}
