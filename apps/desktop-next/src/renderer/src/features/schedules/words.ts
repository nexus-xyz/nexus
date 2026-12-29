import type { Schedule, ScheduleOverlap, ScheduleRun, ScheduleTimes } from '@shared/nexus-kit/protocol/types'

// What a schedule is, in words. A port of the team's page (nexus-desktop-pages schedules.rs, schedules/rows.rs).

export const DAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday']
const DAY = 24 * 60

/** "09:00" for 540. */
export const clockOf = (minute: number) => `${String(Math.floor(minute / 60)).padStart(2, '0')}:${String(minute % 60).padStart(2, '0')}`

const every = (count: number, unit: string) => (count === 1 ? `Every ${unit}` : `Every ${count} ${unit}s`)

/** "Every 2 hours", "Fridays at 09:00", "Mon, Thu at 09:00", "Weekdays at 08:30", "Only when started". */
export function timesOf(when: ScheduleTimes | null | undefined): string {
  if (!when) return "Can't show these times"
  if (when.kind === 'interval') {
    const { minutes } = when
    return minutes % DAY === 0 ? every(minutes / DAY, 'day') : minutes % 60 === 0 ? every(minutes / 60, 'hour') : every(minutes, 'minute')
  }
  if (when.kind === 'weekly') {
    const days = [...when.days].sort((a, b) => a - b)
    const all = days.join('')
    const names = all === '0123456' ? 'Every day' : all === '12345' ? 'Weekdays' : all === '06' ? 'Weekends' : days.length === 1 ? `${DAYS[days[0]!]}s` : days.map((day) => DAYS[day]!.slice(0, 3)).join(', ')
    return `${names} at ${clockOf(when.minute)}`
  }
  return 'Manually'
}

/** "Fri, Dec 26, 09:00", on this computer's clock. */
export function whenOf(at: string): string {
  const time = new Date(at)
  if (Number.isNaN(time.getTime())) return at
  return `${time.toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' })}, ${clockOf(time.getHours() * 60 + time.getMinutes())}`
}

/** How it stands: on or off, and when it runs next. */
export function stateOf(schedule: Schedule): { text: string; tone: 'good' | 'waiting' | 'quiet' } {
  if (schedule.movedToBot) return { text: 'Off here. A bot on this computer runs it now', tone: 'quiet' }
  if (schedule.waitsForPerson && !schedule.enabled) return { text: 'Off, needs your approval', tone: 'waiting' }
  if (!schedule.enabled) return { text: 'Off', tone: 'quiet' }
  if (schedule.newer) return { text: 'On', tone: 'good' }
  return { text: schedule.nextRunAt ? `Next: ${whenOf(schedule.nextRunAt)}` : 'On, runs only when you start it', tone: 'good' }
}

/** What the person can do with it. One from a newer Nexus can only be turned off or deleted, and a bot's only read. */
export const can = ({ newer, movedToBot, enabled }: Schedule) => ({
  change: !newer && !movedToBot,
  toggle: !movedToBot && (enabled || !newer),
  remove: !movedToBot,
})

const HOW: Record<string, string> = { webhook: ' from the webhook', now: ' with Run now' }
/** What one run did: "Started with Run now", "Skipped: the last run is still running." */
export function runOf({ status, trigger, note }: ScheduleRun): string {
  const how = HOW[trigger] ?? ''
  if (status === 'started') return `Started${how}`
  if (status === 'skipped') return note ? (/^skipped/i.test(note) ? note : `Skipped: ${note}`) : 'Skipped'
  if (status === 'failed') return `Failed${how}: ${note || 'the session did not start'}`
  return note || status
}

export const OVERLAPS: { value: ScheduleOverlap & string; label: string }[] = [
  { value: 'skip', label: 'Skip the next run' },
  { value: 'queue', label: 'Queue the next run' },
  { value: 'allow', label: 'Run both' },
]
export const overlapOf = (overlap: ScheduleOverlap) => OVERLAPS.find(({ value }) => value === overlap)?.label ?? overlap

/** By project, the closed ones last. */
export function byProject(list: readonly Schedule[]): { name: string; schedules: Schedule[] }[] {
  const CLOSED = 'Closed projects'
  const groups = new Map<string, Schedule[]>()
  for (const one of list) {
    const name = one.projectName ?? CLOSED
    groups.set(name, [...(groups.get(name) ?? []), one])
  }
  return [...groups].map(([name, schedules]) => ({ name, schedules })).sort((a, b) => Number(a.name === CLOSED) - Number(b.name === CLOSED) || a.name.localeCompare(b.name))
}

/** A POSIX shell's own quotes, so that nothing in a value is read as a command. */
const quoted = (value: string) => `'${value.replaceAll("'", `'\\''`)}'`
export const curlOf = (url: string, token: string) => `curl -X POST ${quoted(url)} -H ${quoted(`Authorization: Bearer ${token}`)}`
