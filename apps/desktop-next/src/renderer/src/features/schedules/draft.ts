import type { Schedule, ScheduleTimes } from '@shared/nexus-kit/protocol/types'
import type { ScheduleChange } from '@/models/schedules'
import { clockOf } from './words'

// The form of a schedule, and what it sends.

export const UNITS = { minutes: 1, hours: 60, days: 1440 } as const
export type Unit = keyof typeof UNITS
export type Kind = ScheduleTimes['kind']

export interface Draft {
  project: string
  title: string
  prompt: string
  kind: Kind
  every: string
  unit: Unit
  days: number[]
  at: string
  agent?: string
  /** Undefined: the agent's own. */
  model?: string
  effort?: string
  mode?: string
  provider?: string
  worktree: boolean
  repo: string
  runsPerDay: string
  catchUp: boolean
  overlap: string
  /** Minutes. Empty: no limit. */
  timeout: string
}

export const emptyDraft = (project: string): Draft => ({
  project,
  title: '',
  prompt: '',
  kind: 'weekly',
  every: '1',
  unit: 'hours',
  days: [1, 2, 3, 4, 5],
  at: '09:00',
  worktree: true,
  repo: '',
  runsPerDay: '12',
  catchUp: true,
  overlap: 'skip',
  timeout: '',
})

export function draftOf(schedule: Schedule, prompt: string): Draft {
  const { when } = schedule
  const minutes = when?.kind === 'interval' ? when.minutes : 60
  const unit: Unit = minutes % UNITS.days === 0 ? 'days' : minutes % UNITS.hours === 0 ? 'hours' : 'minutes'
  const base = emptyDraft(schedule.project)
  return {
    ...base,
    title: schedule.title,
    prompt,
    kind: when?.kind ?? base.kind,
    every: String(minutes / UNITS[unit]),
    unit,
    ...(when?.kind === 'weekly' && { days: when.days, at: clockOf(when.minute) }),
    agent: schedule.agent,
    model: schedule.model ?? undefined,
    effort: schedule.effort ?? undefined,
    mode: schedule.mode,
    provider: schedule.provider,
    worktree: schedule.worktree,
    repo: schedule.repo ?? '',
    runsPerDay: String(schedule.runsPerDay),
    catchUp: schedule.catchUp,
    overlap: schedule.overlap,
    timeout: schedule.timeoutMinutes ? String(schedule.timeoutMinutes) : '',
  }
}

const whole = (text: string) => (/^\d{1,6}$/.test(text.trim()) ? Number(text) : NaN)
const within = (value: number, least: number, most: number) => value >= least && value <= most

type Problem = { field: keyof Draft; message: string }

function timesOf({ kind, every, unit, days, at }: Draft): ScheduleTimes | Problem {
  if (kind === 'manual') return { kind }
  if (kind === 'interval') {
    const minutes = whole(every) * UNITS[unit]
    return within(minutes, 10, 7 * UNITS.days) ? { kind, minutes } : { field: 'every', message: 'Pick a time between 10 minutes and 7 days.' }
  }
  if (!days.length) return { field: 'days', message: 'Pick at least one day.' }
  const [, hour, minute] = /^(\d{1,2}):(\d{2})$/.exec(at.trim()) ?? []
  if (!hour || Number(hour) > 23 || Number(minute) > 59) return { field: 'at', message: 'Write the time as 09:00.' }
  return { kind, days: [...days].sort((a, b) => a - b), minute: Number(hour) * 60 + Number(minute) }
}

/** What the draft asks for, or what to fix first. */
export function requestOf(draft: Draft): ScheduleChange | Problem {
  if (!draft.project) return { field: 'project', message: 'Pick a project.' }
  const prompt = draft.prompt.trim()
  if (!prompt) return { field: 'prompt', message: 'Write the message that each run starts with.' }
  const when = timesOf(draft)
  if ('field' in when) return when
  const runsPerDay = whole(draft.runsPerDay)
  if (!within(runsPerDay, 1, 48)) return { field: 'runsPerDay', message: 'Maximum runs per day must be from 1 to 48.' }
  const timeoutMinutes = draft.timeout.trim() ? whole(draft.timeout) : 0
  if (!within(timeoutMinutes, 0, 1440)) return { field: 'timeout', message: 'Stop after must be from 1 to 1440 minutes.' }
  return {
    project: draft.project,
    prompt,
    title: draft.title.trim(),
    when,
    agent: draft.agent,
    // `default` takes away what an edited schedule had.
    model: draft.model ?? 'default',
    effort: draft.effort ?? 'default',
    mode: draft.mode,
    provider: draft.provider,
    worktree: draft.worktree,
    repo: draft.worktree ? draft.repo.trim() : '',
    runsPerDay,
    catchUp: draft.catchUp,
    overlap: draft.overlap,
    timeoutMinutes,
  }
}
