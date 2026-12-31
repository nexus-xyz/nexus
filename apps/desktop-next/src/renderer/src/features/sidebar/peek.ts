import type { Background } from '@shared/nexus-kit/protocol/types'
import { age } from '@/lib/format'

// What the hover card of a session row lists: the work its agent left running past its turn, and when it wakes. The
// same as Nexus GPUI's card (session_peek_background.rs, session_peek_wake.rs).

/** The card lists this many of each, then "+N more". */
export const SHOWN = 4

export interface WorkLine {
  kind: 'agent' | 'shell' | 'session'
  text: string
  /** What it is and how long it has run: "sub-agent · 4m", "2m", "subsession". */
  meta: string
}

const ran = (startedAt: string | null | undefined, now: number) => {
  const at = startedAt ? Date.parse(startedAt) : NaN
  if (Number.isNaN(at)) return undefined
  const was = age(at, now)
  return was === 'now' ? '<1m' : was
}

function capped(lines: WorkLine[], total: number) {
  return { lines: lines.slice(0, SHOWN), more: Math.max(total, lines.length) - Math.min(lines.length, SHOWN) }
}

/**
 * What the agent waits on, newest first, and the commands that only run, such as a dev server. Each is at most `SHOWN`,
 * with how many more there are past it. `titleOf` names a session that it waits on.
 */
export function workOf(background: Background, now: number, titleOf: (session: string) => string | undefined) {
  const line = (waits: boolean) =>
    background.work
      .filter((work) => work.waits === waits)
      .reverse()
      .map(({ kind, title, startedAt }): WorkLine => {
        const time = ran(startedAt, now)
        if (kind === 'agent') return { kind: 'agent', text: title.trim() || 'A sub-agent', meta: time ? `sub-agent · ${time}` : 'sub-agent' }
        return { kind: 'shell', text: title.split('\n')[0]!.trim() || 'A command', meta: time ?? '' }
      })
  const sessions = background.sessions.map((id): WorkLine => {
    const title = titleOf(id)
    return { kind: 'session', text: title ? `Waits on “${title}”` : 'Waits on a subsession', meta: 'subsession' }
  })
  return { waiting: capped([...sessions, ...line(true)], background.waiting), running: capped(line(false), background.running) }
}

/** How long until `at`, rounded up to the minute: "in 18m", "in 1h 5m". Undefined once it is due. */
export function until(at: number, now: number): string | undefined {
  if (at <= now) return undefined
  const minutes = Math.ceil((at - now) / 60_000)
  const [h, m] = [Math.floor(minutes / 60), minutes % 60]
  return `in ${h === 0 ? `${m}m` : m === 0 ? `${h}h` : `${h}h ${m}m`}`
}

/** When a scheduled session goes on: "Wakes at 14:32 · in 18m", or "Wakes now" once it is due. */
export function wakeWords(at: number, now: number, clock: (at: number) => string): string {
  const left = until(at, now)
  return left ? `Wakes at ${clock(at)} · ${left}` : 'Wakes now'
}

/** "Checked just now", "Checked 5m ago". */
export function checkedWords(at: number, now: number): string {
  const was = age(at, now)
  return was === 'now' ? 'Checked just now' : `Checked ${was} ago`
}
