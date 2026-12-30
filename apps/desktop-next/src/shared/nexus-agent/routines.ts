import { list, num, obj, str } from '../rest/read'

// What Nexus does for the person at set times, and what each run said: `/agent/routines` of the agent service. On the
// screen it is a schedule. It is read strictly, since a person agrees to what they see here.

const DAYS = ['sun', 'mon', 'tue', 'wed', 'thu', 'fri', 'sat'] as const
/** `days`: 0 is Sunday, as in the app's other schedules. */
export type RoutineTimes = { at: string; days: number[]; timezone: string } | { everySeconds: number; timezone: string }
export interface RoutineRun {
  at: string
  outcome: 'done' | 'nothing' | 'failed'
  /** The answer, in Markdown. */
  text?: string
  error?: string
  /** The changes it wants to make, each waiting for a yes. */
  asks: number
}
export interface Routine {
  id: string
  title: string
  prompt: string
  said: string
  times: RoutineTimes
  since: string
  /** Undefined: paused, or not known. */
  next?: string
  paused: boolean
  last?: RoutineRun
}
export interface RoutinesView {
  routines: Routine[]
  max: number
}
/** What Nexus offers to do. It goes back to the service as it came, with the zone the person is in. */
export interface RoutineProposal {
  title: string
  prompt: string
  said: string
  schedule: Record<string, unknown>
}

const time = (value: unknown) => (Number.isNaN(Date.parse(str(value))) ? undefined : str(value))
const line = (value: unknown) => str(value).trim() || undefined

export function timesOf(value: unknown): RoutineTimes | undefined {
  const { at, days, everySeconds, timezone } = obj(value)
  if (!str(timezone)) return undefined
  if (everySeconds !== undefined) return at === undefined && Number.isInteger(everySeconds) && num(everySeconds)! >= 60 ? { everySeconds: num(everySeconds)!, timezone: str(timezone) } : undefined
  if (!/^([01]\d|2[0-3]):[0-5]\d$/.test(str(at))) return undefined
  if (days === undefined) return { at: str(at), days: [0, 1, 2, 3, 4, 5, 6], timezone: str(timezone) }
  const found = Array.isArray(days) ? days.map((day) => DAYS.indexOf(day as (typeof DAYS)[number])) : []
  // A day that does not read would show fewer runs than there are.
  return found.length && !found.includes(-1) ? { at: str(at), days: [...new Set(found)].sort(), timezone: str(timezone) } : undefined
}

export function runOf(value: unknown): RoutineRun | undefined {
  const { at, outcome, text, error, asks } = obj(value)
  const how = (['done', 'nothing', 'failed'] as const).find((one) => one === outcome)
  return how && time(at) ? { at: str(at), outcome: how, text: line(text), error: line(error), asks: num(asks) ?? 0 } : undefined
}

export function routineOf(value: unknown): Routine | undefined {
  const { id, title, prompt, said, schedule, since, nextRunAt, paused, lastRun } = obj(value)
  const times = timesOf(schedule)
  if (!/^r[1-9]\d{0,3}$/.test(str(id)) || !line(title) || !line(prompt) || !times || !time(since)) return undefined
  return { id: str(id), title: line(title)!, prompt: line(prompt)!, said: str(said), times, since: str(since), next: time(nextRunAt), paused: paused === true, last: runOf(lastRun) }
}

/** The morning look is one too. It has its own switch in Permissions, and what it finds goes in its session. */
const isLook = (value: Record<string, unknown>) => !!str(obj(value.look).conversation)
export const routinesOf = (body: unknown): Routine[] => list(obj(body).routines).flatMap((one) => (isLook(one) ? [] : (routineOf(one) ?? [])))

export function proposalOf(value: unknown): RoutineProposal | undefined {
  const { title, prompt, said, schedule } = obj(value)
  return line(title) && line(prompt) && timesOf(schedule) ? { title: str(title), prompt: str(prompt), said: str(said), schedule: obj(schedule) } : undefined
}

/** The same request as one that is kept already: the card of an old answer does not offer it again. */
export const keptFrom = (routines: readonly Routine[], { prompt, said }: RoutineProposal): Routine | undefined => routines.find((one) => one.prompt === prompt.trim() && one.said === (said.trim() || prompt.trim()))
