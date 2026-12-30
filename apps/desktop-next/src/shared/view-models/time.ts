/** A wire time in ms since 1970. One that does not read counts as the oldest. */
export const millis = (time: string): number => optionalMillis(time) ?? 0

export function optionalMillis(time: string | null | undefined): number | undefined {
  const at = Date.parse(time ?? '')
  return Number.isNaN(at) ? undefined : at
}

/** `ms` as the wire writes a time. */
export const wireTime = (ms: number): string => new Date(ms).toISOString().replace('.000Z', 'Z')

const DAY_MS = 86_400_000

/** When a limit resets, in the person's time zone: "today at 3:40 PM", "Fri at 9:00 AM". A port of limit_stop.rs. */
export function resetsOn(at: number, now: number, timeZone?: string): string {
  const part = (ms: number, options: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat('en-US', { ...options, timeZone }).format(ms)
  // Newer ICU data puts a narrow no-break space before AM and PM.
  const time = part(at, { hour: 'numeric', minute: '2-digit', hour12: true }).replace(/\s/g, ' ')
  const date = (ms: number) => Date.parse(`${part(ms, { year: 'numeric', month: '2-digit', day: '2-digit' })} UTC`)
  const days = Math.round((date(at) - date(now)) / DAY_MS)
  if (days <= 0) return `today at ${time}`
  if (days === 1) return `tomorrow at ${time}`
  if (days < 7) return `${part(at, { weekday: 'short' })} at ${time}`
  return `${part(at, { month: 'short', day: 'numeric' })} at ${time}`
}

/** The same in one short line, which names the day only when it is not today: "at 3:40 PM", "tomorrow at 9:00 AM". */
export const resetsSoon = (at: number, now: number, timeZone?: string): string => resetsOn(at, now, timeZone).replace(/^today /, '')
