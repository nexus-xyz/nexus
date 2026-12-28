// When a snoozed session comes back: the choices offered, and how a wake time reads. As the GPUI app's snooze.rs.

const HOUR = 3_600_000
/** The hours "tonight", "tomorrow morning" and "next week" (a Monday) come back at. */
const TONIGHT = 19
const MORNING = 9

/** The choices at `now`, soonest first. Tonight is left out once it is less than an hour away. */
export function snoozePresets(now: number): { label: string; at: number }[] {
  const at = (days: number, hour: number) => {
    const day = new Date(now)
    day.setDate(day.getDate() + days)
    day.setHours(hour, 0, 0, 0)
    return day.getTime()
  }
  const tonight = at(0, TONIGHT)
  // Monday morning, a week on when today is Monday.
  const monday = (8 - new Date(now).getDay()) % 7 || 7
  return [
    { label: 'For 1 hour', at: now + HOUR },
    ...(tonight - now > HOUR ? [{ label: 'Until tonight', at: tonight }] : []),
    { label: 'Until tomorrow morning', at: at(1, MORNING) },
    // On a Sunday next week begins tomorrow: one choice, not two for the same time.
    ...(monday > 1 ? [{ label: 'Until next week', at: at(monday, MORNING) }] : []),
  ]
}

/** "9:00 AM", "tomorrow, 9:00 AM", "Mon, Nov 3, 9:00 AM". */
export function wakeText(at: number, now: number): string {
  const when = new Date(at)
  const time = when.toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' })
  const day = when.toDateString()
  if (day === new Date(now).toDateString()) return time
  const next = new Date(now)
  next.setDate(next.getDate() + 1)
  if (day === next.toDateString()) return `tomorrow, ${time}`
  return `${when.toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' })}, ${time}`
}
