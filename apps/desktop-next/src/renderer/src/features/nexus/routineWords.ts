import type { Routine, RoutineRun, RoutineTimes } from '@shared/nexus-agent/routines'
import { timesOf, whenOf } from '@/features/schedules'

export const here = () => Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC'

/** "Weekdays at 09:00", and whose clock when it is not this one's: the times are of where the person said yes. */
export function runsAt(times: RoutineTimes, zone = here()): string {
  if ('everySeconds' in times) return timesOf({ kind: 'interval', minutes: Math.round(times.everySeconds / 60) })
  const [hours = 0, minutes = 0] = times.at.split(':').map(Number)
  const words = timesOf({ kind: 'weekly', days: times.days, minute: hours * 60 + minutes })
  return times.timezone === zone ? words : `${words}, ${times.timezone.replace(/_/g, ' ')}${times.timezone === 'UTC' ? '' : ' time'}`
}

/** "Today, 09:00", "Tomorrow, 09:00", or the day. */
export function nextOf(at: string, now: number): string {
  const time = Date.parse(at)
  if (time <= now) return 'Now'
  const day = new Date(now)
  const clock = whenOf(at).split(', ').at(-1)!
  if (new Date(time).toDateString() === day.toDateString()) return `Today, ${clock}`
  day.setDate(day.getDate() + 1)
  return new Date(time).toDateString() === day.toDateString() ? `Tomorrow, ${clock}` : whenOf(at)
}

export const stateOf = ({ paused, next, last }: Routine, now: number): { text: string; bad?: boolean } =>
  last?.outcome === 'failed' ? { text: 'Last run failed', bad: true } : { text: paused ? 'Paused' : next ? nextOf(next, now) : '' }

/** What a run without an answer says. */
export const saidOf = ({ outcome, text, error }: RoutineRun): string | undefined => (outcome === 'failed' ? (error ?? "It didn't finish.") : outcome === 'nothing' ? 'Nothing new.' : text ? undefined : 'Done.')
export const asksOf = ({ asks }: RoutineRun): string | undefined => (asks > 0 ? `${asks === 1 ? '1 change waits' : `${asks} changes wait`} for your approval` : undefined)

/** The first run starts with the yes. For as long as it can take, the page looks for it. */
const FIRST_RUN = 10 * 60_000
export const startsNow = ({ since }: Routine, runs: readonly RoutineRun[], now: number) => runs.length === 0 && now - Date.parse(since) < FIRST_RUN
