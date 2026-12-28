import { cpus } from 'node:os'
import { ipcMain, powerMonitor } from 'electron'
import { CAUSES, DOINGS, type Late, readLate, startClock } from '@shared/stoodStill'
import { log } from './log'
import { surfaceOf } from './security'

// Once, a page stood still for 22 s and nothing was left to say why (docs/ARCHITECTURE.md, "Open: one frame of 22 s").
// So each time the page, main or the host stands still for over 2 s, a line goes to the app's log: how long, which one,
// what it did, whether it worked or waited, and how busy the computer was. Nothing of the person's is in it.

/** A note waits this long, for word that the computer slept. */
const WAIT = 5_000
/** After sleep everything is late for a while. */
const WAKING = 10_000
/** Lines in an hour: a computer that is always too busy does not fill the log. */
const HOURLY = 60

const NAMES = { page: 'the page', picture: "the page's picture", main: 'the main process', host: 'the host process' } as const
const seconds = (ms: number) => `${(ms / 1_000).toFixed(1)} s`

/** The line for a note. `busy`: how much of the computer's processor was in use meanwhile, from 0 to 1. */
export function lineOf({ who, ms, worked, doing, code }: Late, busy: number | null): string {
  const parts = [`${NAMES[who]} stood still for over ${seconds(ms)} ${DOINGS[doing]}`]
  if (worked !== null) parts.push(`it had the processor for ${seconds(worked)} of it`)
  if (busy !== null) parts.push(`the computer was ${Math.round(busy * 100)}% busy`)
  if (code) parts.push(`its code took ${seconds(code.script)} and layout ${seconds(code.layout)}, the longest piece by ${CAUSES[code.cause]}${code.place ? ` (${code.place})` : ''}`)
  return parts.join('; ')
}

export interface Span {
  from: number
  to: number
}
/** Whether a note falls in a time when standing still is right: the computer slept, or a question of the system waited for an answer. */
export const excused = ({ ms, until }: Pick<Late, 'ms' | 'until'>, spans: readonly Span[]) => spans.some(({ from, to }) => from <= until && to >= until - ms)

export interface Busy {
  at: number
  idle: number
  all: number
}
/** How busy the computer was between now and the last look from before the note's time. */
export function busyIn({ ms, until }: Pick<Late, 'ms' | 'until'>, looks: readonly Busy[]): number | null {
  const before = looks.findLast(({ at }) => at <= until - ms) ?? looks[0]
  const after = looks.find(({ at }) => at >= until) ?? looks.at(-1)
  if (!before || !after || after.all <= before.all) return null
  return 1 - (after.idle - before.idle) / (after.all - before.all)
}
function look(): Busy {
  let [idle, all] = [0, 0]
  for (const { times } of cpus()) {
    idle += times.idle
    all += times.user + times.nice + times.sys + times.idle + times.irq
  }
  return { at: Date.now(), idle, all }
}

let spans: Span[] = []
let looks: Busy[] = []
let written: number[] = []
let calledAt = 0

/** A window asked main for something: what a stop right after it may come from. */
export const called = () => void (calledAt = Date.now())

/** Runs what holds this process until the person answers. */
export function whileAsking<T>(ask: () => T): T {
  const from = Date.now()
  try {
    return ask()
  } finally {
    // The clock's own turn comes a little later.
    spans.push({ from, to: Date.now() + 1_000 })
  }
}

export function noteLate(late: Late) {
  looks.push(look())
  setTimeout(() => {
    const now = Date.now()
    spans = spans.filter(({ to }) => now - to < 600_000)
    if (excused(late, spans)) return
    written = written.filter((at) => now - at < 3_600_000)
    if (written.length >= HOURLY) return
    written.push(now)
    log('warn', lineOf(late, busyIn(late, looks)) + (written.length === HOURLY ? '; the next ones of this hour are not noted' : ''))
  }, WAIT)
}

export function startStoodStill() {
  const startedAt = Date.now()
  looks.push(look())
  setInterval(() => (looks = [...looks.slice(-29), look()]), 10_000)
  startClock({
    worked: () => {
      const { user, system } = process.cpuUsage()
      return (user + system) / 1_000
    },
    late: (ms, until, worked) => noteLate({ who: 'main', ms, until, worked, doing: until - ms - startedAt < 10_000 ? 'starting' : calledAt >= until - ms - 1_500 ? 'asked' : 'nothing' }),
  })
  ipcMain.on('stood-still', (event, told: unknown) => {
    const late = surfaceOf(event) === null ? null : readLate(told)
    if (late) noteLate(late)
  })
  // Sleep and a locked screen: no picture is due, and clocks stop.
  for (const [ends, starts] of [['resume', 'suspend'], ['unlock-screen', 'lock-screen']] as const) {
    let open: Span | undefined
    powerMonitor.on(starts as 'suspend', () => spans.push((open = { from: Date.now(), to: Infinity })))
    powerMonitor.on(ends as 'resume', () => {
      const now = Date.now()
      if (open) open.to = now + WAKING
      else spans.push({ from: now - 1_000, to: now + WAKING })
      open = undefined
    })
  }
}
