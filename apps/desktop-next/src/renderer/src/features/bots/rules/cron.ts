// A cron line: read, said in plain words, and its next runs. A port of bot_cron.rs, which reads it as Gateway does.
//
// A `Wall` is the time that a clock on the wall of some time zone shows, as if that zone were UTC.

export type Wall = number
export const PARTS = ['minute', 'hour', 'day', 'month', 'weekday'] as const
export type Part = (typeof PARTS)[number]
const RANGES: Record<Part, [number, number]> = { minute: [0, 59], hour: [0, 23], day: [1, 31], month: [1, 12], weekday: [0, 7] }
export const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
export const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']
const DAYS_LONG = ['Sundays', 'Mondays', 'Tuesdays', 'Wednesdays', 'Thursdays', 'Fridays', 'Saturdays']
const MONTH_DAYS = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
const SHORT: Record<string, string> = { '@hourly': '0 * * * *', '@daily': '0 0 * * *', '@midnight': '0 0 * * *', '@weekly': '0 0 * * 0', '@monthly': '0 0 1 * *', '@yearly': '0 0 1 1 *', '@annually': '0 0 1 1 *' }

/** Why a line cannot be saved, and which part to fix. */
export class CronError extends Error {
  constructor(
    message: string,
    readonly part?: Part,
  ) {
    super(message)
  }
}

export interface Cron {
  /** The line in numbers, as it is sent. */
  line: string
  fields: string[]
  sets: number[][]
}

/** "a, b and c" */
export const join = (items: readonly (string | number)[], last: string) => (items.length < 2 ? items.join('') : `${items.slice(0, -1).join(', ')} ${last} ${items.at(-1)}`)

function numeric(text: string): string[] {
  const words = text.trim().split(/\s+/).filter(Boolean)
  const short = words.length === 1 && Object.hasOwn(SHORT, words[0]!.toLowerCase()) && SHORT[words[0]!.toLowerCase()]
  if (short) return short.split(' ')
  if (words.length !== 5) return words
  const named = (field: string, names: readonly string[], base: number) => names.reduce((out, name, at) => [name.toUpperCase(), name.toLowerCase(), name].reduce((all, one) => all.replaceAll(one, String(at + base)), out), field)
  return [words[0]!, words[1]!, words[2]!, named(words[3]!, MONTHS, 1), named(words[4]!, DAYS, 0)]
}

function valuesOf(part: Part, text: string): number[] {
  const [low, high] = RANGES[part]
  const values = new Set<number>()
  for (const item of text.split(',')) {
    const bad = () => new CronError(`The ${part} can't be “${item}”. Use numbers, *, commas, dashes or slashes.`, part)
    const number = (value: string) => {
      if (!/^\d{1,9}$/.test(value)) throw bad()
      return Number(value)
    }
    const slash = item.indexOf('/')
    const base = slash < 0 ? item : item.slice(0, slash)
    const step = slash < 0 ? 1 : number(item.slice(slash + 1))
    if (step === 0) throw new CronError(`The ${part} can't step by 0.`, part)
    const dash = base.indexOf('-')
    const from = base === '*' ? low : number(dash < 0 ? base : base.slice(0, dash))
    const to = base === '*' ? high : dash >= 0 ? number(base.slice(dash + 1)) : slash >= 0 ? high : from
    for (const value of [from, to]) if (value < low || value > high) throw new CronError(`The ${part} can't be ${value}. Use ${low} to ${high}.`, part)
    if (from > to) throw new CronError(`The ${part} ${from}-${to} is the wrong way around. Put the smaller number first.`, part)
    for (let value = from; value <= to; value += step) values.add(part === 'weekday' ? value % 7 : value)
  }
  return [...values].sort((a, b) => a - b)
}

/** Throws a `CronError`. */
export function parseCron(text: string): Cron {
  const fields = numeric(text)
  if (fields.length === 0) throw new CronError('Enter a cron expression, such as 0 9 * * 1-5.')
  if (fields.length !== 5) throw new CronError(`A cron expression has 5 parts: minute, hour, day, month, weekday. This one has ${fields.length}.`)
  const sets = PARTS.map((part, at) => valuesOf(part, fields[at]!))
  const [days, months] = [sets[2]!, sets[3]!]
  if (fields[4] === '*' && !months.some((month) => days[0]! <= MONTH_DAYS[month - 1]!)) throw new CronError(`Day ${days[0]} never comes in ${join(months.map((month) => MONTHS[month - 1]!), 'or')}.`, 'day')
  return { line: fields.join(' '), fields, sets }
}

export const runsPerHour = ({ sets }: Cron) => sets[0]!.length

const DAY = 86_400_000
/** Its next runs after `after`. */
export function nextRuns({ fields, sets }: Cron, after: Wall, count: number): Wall[] {
  const [minutes, hours, days, months, weekdays] = sets as [number[], number[], number[], number[], number[]]
  // With both a day and a weekday, either is enough.
  const either = fields[2] !== '*' && fields[4] !== '*'
  const runs: Wall[] = []
  // Nine years: a leap day on a given weekday.
  for (let day = Math.floor(after / DAY) * DAY, n = 0; n < 366 * 9 && runs.length < count; day += DAY, n++) {
    const date = new Date(day)
    if (!months.includes(date.getUTCMonth() + 1)) continue
    const [onDay, onWeekday] = [days.includes(date.getUTCDate()), weekdays.includes(date.getUTCDay())]
    if (either ? !onDay && !onWeekday : !onDay || !onWeekday) continue
    for (const hour of hours) for (const minute of minutes) {
      const at = day + (hour * 60 + minute) * 60_000
      if (at > after && runs.length < count) runs.push(at)
    }
  }
  return runs
}

const two = (value: number) => String(value).padStart(2, '0')
/** "Today 12:30", "Wed, Dec 16, 09:00", "Fri, Jan 1 2027, 09:00" */
export function stamp(at: Wall, now: Wall): string {
  const [date, today] = [new Date(at), new Date(now)]
  const time = `${two(date.getUTCHours())}:${two(date.getUTCMinutes())}`
  if (Math.floor(at / DAY) === Math.floor(now / DAY)) return `Today ${time}`
  const year = date.getUTCFullYear() === today.getUTCFullYear() ? '' : ` ${date.getUTCFullYear()}`
  return `${DAYS[date.getUTCDay()]}, ${MONTHS[date.getUTCMonth()]} ${date.getUTCDate()}${year}, ${time}`
}

const formats = new Map<string, Intl.DateTimeFormat>()
/** What the clock of `zone` shows at `now`. Undefined: this computer does not know the zone. */
export function wallOf(now: number, zone: string): Wall | undefined {
  try {
    let format = formats.get(zone)
    if (!format) formats.set(zone, (format = new Intl.DateTimeFormat('en-US', { timeZone: zone, hourCycle: 'h23', year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric', second: 'numeric' })))
    const part = Object.fromEntries(format.formatToParts(now).map(({ type, value }) => [type, Number(value)]))
    return Date.UTC(part.year!, part.month! - 1, part.day, part.hour, part.minute, part.second)
  } catch {
    return undefined
  }
}
export const localZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC'

function weekdayWords(days: readonly number[]): string {
  const key = days.join('')
  if (key === '0123456') return 'Every day'
  if (key === '12345') return 'Weekdays'
  if (key === '06') return 'Weekends'
  return days.length === 1 ? DAYS_LONG[days[0]!]! : join(days.map((day) => DAYS[day]!), 'and')
}
/** A day's name keeps its capital in the middle of a sentence. */
const lower = (text: string) => (/^(Every|Weekdays|Weekends|On |Monthly)/.test(text) ? text[0]!.toLowerCase() + text.slice(1) : text)

/** "Weekdays at 09:00", "Every 15 minutes", "On day 1, or on Mondays at 08:00" */
export function cronWords({ fields, sets }: Cron): string {
  const [minute, hour, day, month, weekday] = fields as [string, string, string, string, string]
  const [minutes, hours, days, months, weekdays] = sets as [number[], number[], number[], number[], number[]]
  const every = (field: string) => /^\*\/(\d+)$/.exec(field)?.[1]
  const past = minutes.length === 1 && minutes[0] !== 0 ? `, ${minutes[0]} min past` : ''
  let clock = false
  let when: string
  if (minute === '*') when = hour === '*' ? 'Every minute' : `Every minute from ${join(hours.slice(0, 4).map((at) => `${two(at)}:00`), 'and')}`
  else if (every(minute) && hour === '*') when = `Every ${Number(every(minute))} minutes`
  else if (hour === '*') when = minutes.length === 1 ? `Every hour${past}` : `Every hour at ${join(minutes.map((at) => `:${two(at)}`), 'and')}`
  else if (every(hour) && minutes.length === 1) when = `Every ${Number(every(hour))} hours${past}`
  else {
    clock = true
    const times = hours.flatMap((h) => minutes.map((m) => `${two(h)}:${two(m)}`))
    when = times.length <= 4 ? `at ${join(times, 'and')}` : `${times.length} times a day, ${times[0]} to ${times.at(-1)}`
  }
  const onDays = `day ${join(days.slice(0, 6), 'and')}`
  const [anyDay, anyWeekday] = [day === '*', weekday === '*']
  let on: string | undefined
  if (!anyDay && !anyWeekday) on = `On ${onDays}, or on ${lower(weekdayWords(weekdays))}`
  else if (!anyDay) on = month === '*' ? `Monthly on ${onDays}` : `On ${onDays}`
  else if (!anyWeekday) on = weekdayWords(weekdays)
  else if (clock) on = 'Every day'
  const inMonths = month === '*' ? '' : ` in ${join(months.map((at) => MONTHS[at - 1]!), 'and')}`
  if (!on) return `${when}${inMonths}`
  return clock ? `${on}${when.startsWith('at ') ? '' : ','} ${when}${inMonths}` : `${when}${anyDay ? ' on ' : ', '}${lower(on)}${inMonths}`
}
