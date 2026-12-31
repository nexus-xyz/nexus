import type { CloudMachine } from '@shared/rest/cloud'
import { isComing, startTook } from './state'

// What a cloud machine's state says to the person: the line over the message box and the list in Settings. Pure.

export interface Line {
  tone: 'coming' | 'asleep' | 'failed'
  text: string
  detail?: string
  wake?: 'Wake' | 'Try again'
  /** When the step that runs began. */
  since?: number
  /** The steps before it, with how long each took. */
  done?: { text: string; took: number }[]
  /** The person's settings are why it slept. */
  settings?: true
  /** The server's own words, for whoever asks. */
  raw?: string
}

/** While it runs, and once it is done. A step that this app does not know is left out. */
const STEPS: Record<string, [string, string]> = {
  machine: ['Getting a machine', 'Machine ready'],
  connect: ['Connecting to it', 'Connected'],
  code: ['Downloading the code', 'Code downloaded'],
  setup: ['Running the setup script', 'Setup done'],
  agent: ['Starting the agent', 'Agent started'],
}
function stepsOf({ start = [] }: CloudMachine): Pick<Line, 'since' | 'done'> & { doing?: string } {
  const known = start.filter(({ kind }) => STEPS[kind])
  const now = known.find(({ to }) => to === undefined)
  return { doing: now && STEPS[now.kind]![0], since: now?.from, done: known.flatMap(({ kind, from, to }) => (to === undefined ? [] : [{ text: STEPS[kind]![1], took: to - from }])) }
}

/** Why it slept while something ran. */
function sleptWhile({ work = [], stopReason }: CloudMachine): Line | undefined {
  const ran = stopReason === 'idle' && work.find(({ ignored }) => ignored)
  if (!ran) return undefined
  const why = ran.ignored === 'limit' ? 'It ran longer than the maximum time awake.' : ran.ignored === 'off' ? "Your settings don't let this keep a machine awake." : ''
  return { tone: 'asleep', text: `Fell asleep while ${ran.label.trim() || 'something'} ran`, detail: `${why} Waking the machine doesn't continue it.`.trim(), wake: 'Wake', settings: true }
}

const minutesTo = (at: number, now: number) => Math.max(1, Math.ceil((at - now) / 60_000))
/** The line over a session's message box. Undefined: its machine is up, and there is nothing to say. */
export function lineOf(machine: CloudMachine, now: number, usual?: number, asking = false): Line | undefined {
  const { state, stopReason, error, queuedUntil } = machine
  if (stopReason === 'resize' && !['ready', 'failed', 'gone'].includes(state)) return { tone: 'coming', text: 'Restarting on a bigger machine', detail: 'The machine ran out of memory. Your session continues when the bigger one is ready.' }
  if (machine.start?.length && error && state === 'ready') return { tone: 'failed', text: error }
  if (machine.start?.length && !error && ['queued', 'starting', 'ready'].includes(state) && startTook(machine) === undefined) {
    const { doing, ...steps } = stepsOf(machine)
    if (doing) return { tone: 'coming', text: doing, ...(usual && { detail: `a start usually takes about ${usual} min` }), ...steps }
  }
  if (state === 'queued') return { tone: 'coming', text: queuedUntil ? `Waiting for a machine (about ${minutesTo(queuedUntil, now)} min)` : 'Waiting for a machine' }
  if (state === 'creating') return { tone: 'coming', text: 'Starting a machine' }
  if (isComing(machine)) return { tone: 'coming', text: 'Waking the machine', detail: 'This takes a few seconds.' }
  // Gateway wakes a machine for a message, but not one that the budget stopped.
  if (stopReason === 'budget' && (state === 'sleeping' || state === 'stopping')) return { tone: 'failed', text: 'Stopped: the cloud budget is used up', detail: "Messages won't wake it. Wake it when there is budget again.", wake: 'Wake' }
  if (stopReason === 'not_enabled' && state === 'sleeping') return { tone: 'failed', text: 'Asleep: cloud machines are turned off for this organization', detail: 'An admin turns them on.' }
  const wake = asking ? 'your answer wakes it' : 'send a message to wake it'
  if (state === 'sleeping') return sleptWhile(machine) ?? { tone: 'asleep', text: `Asleep · ${wake}`, wake: 'Wake' }
  // Not asleep yet: it can only wake once it is.
  if (state === 'stopping') return { tone: 'asleep', text: `Going to sleep · ${wake}`, wake: 'Wake' }
  if (state === 'failed') return { tone: 'failed', text: error || 'This cloud machine stopped working.', ...(machine.retry !== false && { wake: 'Try again' as const }) }
  if (state === 'gone') return { tone: 'failed', text: 'The machine was deleted.', detail: 'You can still read the conversation. Start a new session to continue.' }
  if (state === 'ready' && machine.online === false) return { tone: 'coming', text: "The machine isn't responding", detail: "Nexus is trying again. Your messages are sent when it's back." }
  return undefined
}

/** "Awake until 14:20", while the person keeps it awake. */
export const heldFor = ({ hold }: CloudMachine, clock: (at: number) => string) => (hold ? (hold.until === undefined ? 'Awake until its session is archived' : `Awake until ${clock(hold.until)}`) : undefined)
/** What keeps it awake by itself. */
const working = ({ work }: CloudMachine) => {
  const [first, ...more] = work?.filter(({ ignored }) => !ignored) ?? []
  return first && `Running: ${first.label.trim() || 'the agent'}${more.length ? ` and ${more.length} more` : ''}`
}

export type NowRow = { id: string; name: string; state: string; tone: 'awake' | 'soon' | 'other'; line?: string; /** The whole story, for whoever asks. */ more?: string; action?: 'wake' | 'sleep' }

const SOON = 15 * 60_000

/** One machine in the list "Now". `clock` writes a time of day. */
export function nowRow(machine: CloudMachine, now: number, clock: (at: number) => string): NowRow {
  const { id, state, sleepAt, sleepingSince, stopReason, nextRunAt } = machine
  const row = { id, name: machine.title || machine.name || 'Cloud machine' }
  if (state === 'ready') {
    const held = heldFor(machine, clock)
    if (held) return { ...row, state: held, tone: 'awake', action: 'sleep' }
    const soon = sleepAt !== undefined && sleepAt > now && sleepAt - now <= SOON
    return { ...row, state: soon ? `Sleeps in ${minutesTo(sleepAt, now)} min` : 'Awake', tone: soon ? 'soon' : 'awake', line: working(machine), action: 'sleep' }
  }
  if (state === 'sleeping') {
    const slept = sleepingSince === undefined ? '' : `Slept at ${clock(sleepingSince)}${stopReason === 'idle' ? ' when idle' : ''}.`
    const wakes = nextRunAt !== undefined && nextRunAt > now ? `Wakes at ${clock(nextRunAt)}` : undefined
    return { ...row, state: 'Asleep', tone: 'other', line: wakes, more: [slept, wakes && `${wakes} for a scheduled run.`].filter(Boolean).join(' ') || undefined, action: 'wake' }
  }
  const words: Record<string, string> = { queued: 'Waiting for a free machine', stopping: 'Going to sleep', failed: 'Failed', gone: 'Deleted' }
  return { ...row, state: words[state] ?? 'Starting', tone: 'other' }
}

export const minutesLabel = (minutes: number) => (minutes === 0 ? 'Off' : minutes === 60 ? '1 hour' : minutes > 60 && minutes % 60 === 0 ? `${minutes / 60} hours` : `${minutes} min`)

/** The choices up to `max`, and the current one too when it is another. */
export const choices = (values: readonly number[], current: number | null, max = Infinity) =>
  [...new Set([...values.filter((value) => value <= max), ...(current === null ? [] : [current])])].sort((a, b) => a - b)
