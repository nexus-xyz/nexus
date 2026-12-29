import type { AskedAction, AskedSchedule, AskedTimes } from '@shared/nexus-kit/protocol/types'
import { timesOf } from '@/features/schedules'
import { modeWords, NEVER_ASKS, payWords } from '@/lib/agentWords'
import { agentName } from '@/lib/format'

// What an agent's schedule would do, in few lines, for the card that turns it on. A yes allows all of it, so nothing is
// left out: a field that a newer server added shows under its own name.

export interface ScheduleLine {
  kind: 'title' | 'when' | 'where' | 'agent' | 'limits'
  text: string
  detail?: string
  /** Before the detail, in the colour of a warning: it runs with nobody to ask. */
  warn?: string
}
export interface AskedLines {
  lines: ScheduleLine[]
  /** What this app has no words for. */
  rest: [name: string, value: unknown][]
  message: string
}
export interface Around {
  project?: string
  /** Where the schedule lives: with the session that asks. */
  on: 'here' | 'cloud' | 'elsewhere'
  /** The time zone of who reads it. */
  zone: string
}

/** Every field with words here. The type names a field that the protocol gains and this card would miss. */
const SAID: Record<keyof AskedSchedule, true> = { id: true, title: true, prompt: true, agent: true, model: true, mode: true, provider: true, worktree: true, repo: true, when: true, nextRunAt: true, nextRun: true, maxRunsPerDay: true, catchUp: true, webhook: true, overlap: true, timeoutMinutes: true }
const ACTION: Record<keyof AskedAction, true> = { action: true, question: true, detail: true, schedule: true }
const OPEN = { here: 'Runs only while Nexus is open on this computer.', cloud: 'Runs only while this cloud machine is on.', elsewhere: 'Runs only while Nexus is open on the computer of this session.' }
const OVERLAP: Record<string, string> = { skip: 'If a run is still in progress, the next one is skipped.', queue: 'If a run is still in progress, the next one waits.', allow: 'Runs can overlap.' }

const others = (value: object, said: object) => Object.entries(value).filter(([key, one]) => !(key in said) && one !== undefined && one !== null)
const count = (n: number, unit: string) => `${n} ${unit}${n === 1 ? '' : 's'}`

export function askedSchedule(action: AskedAction & { schedule: AskedSchedule }, { project, on, zone }: Around): AskedLines {
  const { schedule } = action
  const { title, when, worktree, repo, webhook } = schedule
  const first = schedule.nextRun ? inZone(schedule.nextRun, zone) : schedule.nextRunAt
  const place = worktree ? `A new worktree${repo ? ` of ${repo}` : ''} for each run` : `In the project's folder${repo ? `, in ${repo}` : ''}`
  const allowed = `Permissions: ${modeWords(schedule.mode)}.`
  const billed = `Billed to ${payWords(schedule.provider, schedule.agent).replace(/^Your /, 'your ')}.`
  return {
    lines: [
      // The question names it. One that does not must not hide what it is called.
      ...(action.question.includes(title) ? [] : [{ kind: 'title' as const, text: title }]),
      { kind: 'when', text: times(when), detail: [first ? `First run: ${first}.` : 'No time starts it.', webhook && 'A webhook can start it too.', OPEN[on]].filter(Boolean).join(' ') },
      { kind: 'where', text: project ?? place, ...(project && { detail: place }) },
      { kind: 'agent', text: `${agentName(schedule.agent)}, ${schedule.model ?? 'default model'}`, ...(schedule.mode === NEVER_ASKS ? { warn: allowed, detail: billed } : { detail: `${allowed} ${billed}` }) },
      {
        kind: 'limits',
        text: [`At most ${count(schedule.maxRunsPerDay, 'run')} a day.`, schedule.catchUp ? 'A missed run starts late.' : 'A missed run is skipped.', OVERLAP[schedule.overlap] ?? `Overlap: ${schedule.overlap}.`, schedule.timeoutMinutes ? `Stops after ${count(schedule.timeoutMinutes, 'minute')}.` : 'No time limit.'].join(' '),
      },
    ],
    rest: [...others(action, ACTION), ...others(schedule, SAID)],
    message: schedule.prompt,
  }
}

/** "Mon 2 Nov 2026, 09:00 (America/Sao_Paulo, UTC-03:00)", without the zone when it is the reader's own. */
const inZone = (words: string, zone: string) => words.replace(/ \(([^,)]+)[^)]*\)$/, (all, name) => (name === zone ? '' : all))

/** Times in words, when the words say all of them; else as they are. */
function times(when: AskedTimes): string {
  const { kind, minutes, days = [], minute, ...more } = when
  if (Object.keys(more).length === 0) {
    if (kind === 'manual' && !minutes && !days.length && typeof minute !== 'number') return timesOf({ kind: 'manual' })
    if (kind === 'interval' && minutes && !days.length && typeof minute !== 'number') return timesOf({ kind: 'interval', minutes })
    if (kind === 'weekly' && !minutes && days.length && days.every((day) => day in [0, 1, 2, 3, 4, 5, 6]) && typeof minute === 'number') return timesOf({ kind: 'weekly', days, minute })
  }
  return JSON.stringify(when)
}
