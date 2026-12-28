import type { AskedAction, AskedSchedule, AskedStart, AskedTimes, SessionRequest } from '@shared/nexus-kit/protocol/types'
import { modeWords as mode, payWords as pays } from '@/lib/agentWords'
import { agentName } from '@/lib/format'

// What a request of the agent says, field by field, for its card. Every field of the request gets a line: one that a
// newer server added shows under its own name, so nothing that a yes starts stays out of sight.

/** A request this app can show and answer. */
export const asksFor = (request: SessionRequest) => (request.kind === 'startSession' && !!request.start) || (request.kind === 'runAction' && !!request.action) || request.kind === 'customAgent'

const PLACES: Record<string, string> = { computer: 'This computer', cloud: 'A cloud machine', agent: 'Where the request says' }
const DAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday']

const yes = (value: boolean | undefined) => (value ? 'Yes' : 'No')

/** Lines in order. A field that `said` names is shown by it; an undefined line is left out, and the rest show raw. */
export function lines(value: object, said: Record<string, [label: string, shown: unknown]>): Record<string, unknown> {
  const shown = Object.values(said).filter(([, one]) => one !== undefined && one !== null)
  const rest = Object.entries(value).filter(([key, one]) => !(key in said) && one !== undefined && one !== null)
  return Object.fromEntries([...shown, ...rest])
}

export function askedStart(start: AskedStart): Record<string, unknown> {
  return lines(start, {
    title: ['Title', start.title],
    agent: ['Agent', agentName(start.agent)],
    model: ['Model', start.model ?? 'Default model'],
    mode: ['Permissions', mode(start.mode)],
    provider: ['Billed to', start.provider ? pays(start.provider, start.agent) : undefined],
    project: ['Project', start.project],
    crossProject: ['Different project', start.crossProject ? "Yes, not this session's project" : undefined],
    place: ['Runs on', PLACES[start.place ?? 'computer'] ?? start.place],
    cloud: ['Cloud', undefined],
    canRemember: ['Remember', undefined],
    review: ['Reviews', start.review ? `Pull request #${start.review}` : undefined],
    // Last: it can be long, and the facts above it are short.
    prompt: ['Task', start.prompt],
  })
}

export function askedAction(action: AskedAction): Record<string, unknown> {
  return {
    ...lines(action, { action: ['Action', action.action], question: ['Question', action.question], detail: ['What it does', action.detail], schedule: ['Schedule', undefined] }),
    ...(action.schedule && askedSchedule(action.schedule)),
  }
}

function askedSchedule(schedule: AskedSchedule): Record<string, unknown> {
  return lines(schedule, {
    title: ['Schedule', schedule.title],
    id: ['Schedule id', schedule.id],
    agent: ['Agent', agentName(schedule.agent)],
    model: ['Model', schedule.model ?? 'Default model'],
    mode: ['Permissions', mode(schedule.mode)],
    provider: ['Billed to', pays(schedule.provider, schedule.agent)],
    when: ['Runs', when(schedule.when)],
    nextRunAt: ['First run', schedule.nextRun ?? schedule.nextRunAt ?? 'Not scheduled'],
    nextRun: ['Next run', undefined],
    maxRunsPerDay: ['Maximum runs per day', String(schedule.maxRunsPerDay)],
    worktree: ['New worktree for each run', yes(schedule.worktree)],
    repo: ['Repository', schedule.repo ?? undefined],
    catchUp: ['Run late if missed', yes(schedule.catchUp)],
    webhook: ['Can be started by a webhook', yes(schedule.webhook)],
    overlap: ['If a run is still in progress', schedule.overlap === 'skip' ? 'Skip the next run' : schedule.overlap === 'queue' ? 'Queue the next run' : schedule.overlap === 'allow' ? 'Run both' : schedule.overlap],
    timeoutMinutes: ['Stops after', schedule.timeoutMinutes ? `${schedule.timeoutMinutes} minutes` : 'No limit'],
    prompt: ['Message for each run', schedule.prompt],
  })
}

/** Times in words, when the words say all of them; else as they are. */
function when({ kind, minutes, days, minute, ...more }: AskedTimes): unknown {
  const all = { kind, minutes, days, minute, ...more }
  if (Object.keys(more).length > 0) return all
  if (kind === 'manual' && !minutes && !days?.length && minute === undefined) return 'Only when someone starts it'
  if (kind === 'interval' && minutes && !days?.length) return `Every ${minutes} minutes`
  if (kind === 'weekly' && days?.length && typeof minute === 'number') return `${days.map((day) => DAYS[day] ?? day).join(', ')} at ${String(Math.floor(minute / 60)).padStart(2, '0')}:${String(minute % 60).padStart(2, '0')}`
  return all
}
