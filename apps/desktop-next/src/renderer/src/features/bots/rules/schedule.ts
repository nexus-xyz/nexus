import type { Schedule } from '@shared/rest/bots'
import { type Cron, CronError, cronWords, nextRuns, type Part, parseCron, runsPerHour, stamp, type Wall } from './cron'

// The schedule editor: friendly ways to set a schedule, each one cron line. A port of bot_schedule.rs.

/** Gateway's own limit for a bot that has none set. */
export const RUNS_PER_HOUR = 20
export const MODES = { hourly: 'Hourly', days: 'On days', monthly: 'Monthly', cron: 'Cron' } as const
export type Mode = keyof typeof MODES
/** Minutes between runs. Each divides a day, so that the runs come at the same times every day. */
export const EVERY: [number, string][] = [
  [15, '15 minutes'],
  [30, '30 minutes'],
  [60, 'hour'],
  [120, '2 hours'],
  [180, '3 hours'],
  [240, '4 hours'],
  [360, '6 hours'],
  [720, '12 hours'],
]

export interface ScheduleDraft {
  mode: Mode
  every: number
  /** Sunday first. */
  days: boolean[]
  dayOfMonth: number
  /** `HH:MM` */
  at: string
  cron: string
  timezone: string
}

export const newSchedule = (timezone: string): ScheduleDraft => ({ mode: 'days', every: 60, days: [false, true, true, true, true, true, false], dayOfMonth: 1, at: '09:00', cron: '0 9 * * 1-5', timezone })

export function parseTime(text: string): [hour: number, minute: number] | undefined {
  const found = /^(\d{1,2}):(\d{1,2})$/.exec(text.trim())
  const [hour, minute] = [Number(found?.[1]), Number(found?.[2])]
  return found && hour < 24 && minute < 60 ? [hour, minute] : undefined
}

/** The cron line that a draft writes. Throws what to fix. */
export function lineOf(draft: ScheduleDraft): string {
  if (draft.mode === 'cron') return draft.cron
  if (draft.mode === 'hourly') return draft.every < 60 ? `*/${draft.every} * * * *` : draft.every === 60 ? '0 * * * *' : `0 */${draft.every / 60} * * *`
  const time = parseTime(draft.at)
  if (!time) throw new CronError('Write the time as 09:00.')
  const [hour, minute] = time
  if (draft.mode === 'monthly') return `${minute} ${hour} ${Math.min(31, Math.max(1, Math.round(draft.dayOfMonth) || 1))} * *`
  const picked = draft.days.flatMap((on, at) => (on ? [at] : [])).join(',')
  if (!picked) throw new CronError('Pick at least one day.')
  return `${minute} ${hour} * * ${picked === '0,1,2,3,4,5,6' ? '*' : picked === '1,2,3,4,5' ? '1-5' : picked}`
}

/** The schedule read and held against the bot's runs an hour. Throws a `CronError`. */
export function checked(draft: ScheduleDraft, cap: number): Cron {
  const cron = parseCron(lineOf(draft))
  if (runsPerHour(cron) > cap) throw new CronError(`That runs ${runsPerHour(cron)} times an hour. This bot can run ${cap}.`, 'minute')
  return cron
}
export const scheduleOf = (draft: ScheduleDraft, cap: number): Schedule => ({ cron: checked(draft, cap).line, timezone: draft.timezone })

export type Reading = { title: string; next: string } | { error: string; part?: Part }
/** What the editor says over its fields. `now`: the clock of the schedule's zone, when it is known here. */
export function readingOf(draft: ScheduleDraft, cap: number, now: Wall | undefined): Reading {
  try {
    const cron = checked(draft, cap)
    const runs = now === undefined ? [] : nextRuns(cron, now, 3).map((run) => stamp(run, now))
    return { title: cronWords(cron), next: runs.length ? `Next: ${runs.join(' · ')}` : '' }
  } catch (error) {
    if (error instanceof CronError) return { error: error.message, part: error.part }
    throw error
  }
}

const written = (draft: ScheduleDraft) => {
  try {
    return lineOf(draft)
  } catch {
    return undefined
  }
}

/** Cron starts from the line that the friendly mode wrote. */
export const switched = (draft: ScheduleDraft, mode: Mode): ScheduleDraft => ({ ...draft, mode, cron: mode === 'cron' && draft.mode !== 'cron' ? (written(draft) ?? draft.cron) : draft.cron })

function asMode(base: ScheduleDraft, mode: Mode, line: string): ScheduleDraft | undefined {
  if (mode === 'hourly') return EVERY.map(([every]) => ({ ...base, mode, every })).find((one) => written(one) === line)
  const [minute, hour, day, month, weekday] = line.split(' ')
  if (!/^\d+$/.test(minute ?? '') || !/^\d+$/.test(hour ?? '') || month !== '*') return undefined
  const at = `${hour!.padStart(2, '0')}:${minute!.padStart(2, '0')}`
  if (mode === 'monthly') return weekday === '*' && /^\d+$/.test(day!) ? { ...base, mode, at, dayOfMonth: Number(day) } : undefined
  if (day !== '*') return undefined
  try {
    const on = parseCron(`0 0 * * ${weekday}`).sets[4]!
    return { ...base, mode, at, days: base.days.map((_, n) => on.includes(n)) }
  } catch {
    return undefined
  }
}

/** The editor for a saved schedule: the friendly mode that writes the same line, else Cron. */
export function draftOfSchedule({ cron, everySeconds, timezone }: Schedule): ScheduleDraft {
  const base = newSchedule(timezone)
  if (!cron) {
    const minutes = Math.floor((everySeconds ?? 3600) / 60)
    const hourly: ScheduleDraft = { ...base, mode: 'hourly', every: EVERY.find(([every]) => every >= minutes)?.[0] ?? 720 }
    return { ...hourly, cron: lineOf(hourly) }
  }
  const raw: ScheduleDraft = { ...base, mode: 'cron', cron }
  return (['days', 'monthly', 'hourly'] as const).map((mode) => asMode(raw, mode, cron)).find((one) => one && written(one) === cron) ?? raw
}
