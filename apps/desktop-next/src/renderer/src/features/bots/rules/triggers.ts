import type { Bot, Named, Trigger, TriggerRequest } from '@shared/rest/bots'
import { CronError, cronWords, localZone, nextRuns, stamp, wallOf } from './cron'
import { checked, draftOfSchedule, newSchedule, RUNS_PER_HOUR, type ScheduleDraft, scheduleOf } from './schedule'

// What wakes a bot: the form's draft, what Gateway stores for it, and the row's words. A port of bot_github.rs,
// bot_slack.rs, bot_linear.rs, bots_triggers.rs, bot_trigger_edit.rs and bot_trigger_rows.rs.

export const PROMPT_MAX = 4000
export const MISSED_RUNS = 'If runs are missed while the bot is paused or Nexus is down, only the latest one runs afterwards.'

type Filter = Record<string, unknown>
const has = (filter: Filter, ...keys: string[]) => Object.keys(filter).every((key) => keys.includes(key))
const text = (value: unknown) => (typeof value === 'string' ? value : undefined)

// ---------- GitHub ----------

export const GITHUB = {
  check: { label: 'A check fails', kind: 'ci_failed', branch: true },
  push: { label: 'A push', kind: 'push', branch: true },
  comment: { label: 'A comment', kind: 'comment', branch: false },
  review: { label: 'A review', kind: 'review', branch: false },
} as const
export type GithubEvent = keyof typeof GITHUB

/** `repo` undefined: any repository. */
export function githubFilter(event: GithubEvent, branch: string, repo?: string): Filter {
  const [on, where] = [branch.trim(), repo?.trim()]
  return { kind: GITHUB[event].kind, ...(on && event === 'check' ? { branch: on } : {}), ...(on && event === 'push' ? { ref: `refs/heads/${on}` } : {}), ...(where ? { repo: where } : {}) }
}
export function readGithub(filter: Filter | undefined): { event: GithubEvent; branch: string; repo?: string } | undefined {
  const event = (Object.keys(GITHUB) as GithubEvent[]).find((one) => GITHUB[one].kind === filter?.kind)
  if (!filter || !event || !has(filter, 'kind', 'branch', 'ref', 'repo')) return undefined
  return { event, branch: text(filter.branch) ?? text(filter.ref)?.replace(/^refs\/heads\//, '') ?? '', repo: text(filter.repo) }
}

/** The triggers that show as one row: those on GitHub that differ only in their repository. */
export function groupsOf(triggers: readonly Trigger[]): Trigger[][] {
  const rows: { key?: string; group: Trigger[] }[] = []
  for (const trigger of triggers) {
    const key = trigger.kind === 'github' && readGithub(trigger.filter)?.repo ? JSON.stringify({ ...requestOf(trigger), filter: Object.entries({ ...trigger.filter, repo: undefined }).sort() }) : undefined
    const row = key && rows.find((one) => one.key === key)
    if (row) row.group.push(trigger)
    else rows.push({ key, group: [trigger] })
  }
  return rows.map(({ group }) => group)
}
export const reposOf = (group: readonly Trigger[]) => group.flatMap(({ filter }) => readGithub(filter)?.repo ?? [])

/** What to do with a GitHub trigger in the shape of an older app: requests that take its place, or why it never runs. */
export function upgradeOf(trigger: Trigger): { rewrite: TriggerRequest[] } | { never: string } | undefined {
  const { kind, filter } = trigger
  if (kind !== 'github' || !filter || 'kind' in filter) return undefined
  if (filter.event === 'pull_request') return { never: "This trigger never runs. Nexus doesn't get PR opens from GitHub yet." }
  if (filter.event === 'issues') return { never: "This trigger never runs. Nexus doesn't get issue opens from GitHub yet." }
  const event = filter.event === 'check_run' ? 'check' : filter.event === 'push' ? 'push' : undefined
  if (!event) return undefined
  const repos = (Array.isArray(filter.repositories) ? filter.repositories : []).flatMap((repo) => text(repo)?.trim() || [])
  return { rewrite: (repos.length ? repos : [undefined]).map((repo) => ({ ...requestOf(trigger), filter: githubFilter(event, text(filter.branch) ?? '', repo) })) }
}

// ---------- Slack ----------

/** Slack's own id of a channel, which its events carry. */
export const isSlackId = (channel: string) => /^[CG][A-Z0-9]+$/.test(channel)
const slackFilter = (channel: string, mentions: boolean): Filter => ({ channel: channel.trim(), ...(mentions ? { kind: 'mention' } : {}) })
export function readSlack(filter: Filter | undefined): { channel: string; mentions: boolean } | undefined {
  const channel = text(filter?.channel)
  if (!filter || channel === undefined || !has(filter, 'channel', 'kind') || ![undefined, 'message', 'mention'].includes(filter.kind as string | undefined)) return undefined
  return { channel, mentions: filter.kind === 'mention' }
}
const slackTitle = (channel: string, mentions: boolean) => `${mentions ? 'An @-mention' : 'A message'} in #${channel.replace(/^#+/, '')}`

// ---------- Linear ----------

export const LINEAR = {
  created: { label: 'An issue is created', kind: 'issue', action: 'create', team: true },
  changed: { label: 'An issue changes', kind: 'issue', action: 'update', team: true },
  comment: { label: 'A comment', kind: 'comment', action: 'create', team: false },
} as const
export type LinearEvent = keyof typeof LINEAR
export function linearFilter(event: LinearEvent, team: string): Filter {
  const { kind, action, team: teamed } = LINEAR[event]
  return { kind, action, ...(teamed && team.trim() ? { teamId: team.trim() } : {}) }
}
export function readLinear(filter: Filter | undefined): { event: LinearEvent; team: string } | undefined {
  const event = (Object.keys(LINEAR) as LinearEvent[]).find((one) => LINEAR[one].kind === filter?.kind && LINEAR[one].action === filter.action)
  if (!filter || !event || !has(filter, 'kind', 'action', 'teamId')) return undefined
  if ('teamId' in filter && (!LINEAR[event].team || text(filter.teamId) === undefined)) return undefined
  return { event, team: text(filter.teamId) ?? '' }
}
const linearTitle = (event: LinearEvent, team: string) => (event === 'comment' ? 'A Linear comment' : `${event === 'created' ? 'A new issue' : 'An issue changes'} in ${team || 'any team'}`)

// ---------- the form ----------

export const KINDS = {
  schedule: { label: 'Schedule', detail: 'Presets or a cron expression' },
  github: { label: 'GitHub event', detail: 'Check, push, comment, review' },
  slack: { label: 'Slack channel', detail: 'A message or an @-mention' },
  linear: { label: 'Linear', detail: 'An issue or a comment' },
} as const
export type AddKind = keyof typeof KINDS

export type TriggerDraft = { prompt: string } & (
  | { kind: 'schedule'; schedule: ScheduleDraft }
  /** `repos` empty: every repository the bot works in. */
  | { kind: 'github'; event: GithubEvent; branch: string; repos: string[] }
  | { kind: 'slack'; channel: string; name: string; mentions: boolean }
  /** `team` empty: every team. */
  | { kind: 'linear'; event: LinearEvent; team: string; name: string }
)

export function emptyDraft(kind: AddKind): TriggerDraft {
  if (kind === 'schedule') return { kind, prompt: '', schedule: newSchedule(localZone()) }
  if (kind === 'github') return { kind, prompt: '', event: 'check', branch: 'main', repos: [] }
  if (kind === 'slack') return { kind, prompt: '', channel: '', name: '', mentions: false }
  return { kind, prompt: '', event: 'created', team: '', name: '' }
}

/** What to fix first. */
export function draftError(draft: TriggerDraft, cap = RUNS_PER_HOUR): string | undefined {
  if (!draft.prompt.trim()) return 'Write instructions for this trigger.'
  if ([...draft.prompt.trim()].length > PROMPT_MAX) return 'That is too long. Keep it to 4,000 characters.'
  if (draft.kind === 'slack' && !draft.channel.trim()) return 'Pick the channel.'
  if (draft.kind !== 'schedule') return undefined
  try {
    checked(draft.schedule, cap)
  } catch (error) {
    if (!(error instanceof CronError)) throw error
    return 'Fix the schedule first.'
  }
}

/** What to save for a draft with no error. One on GitHub is one trigger for each repository. `every`: those the bot works in. */
export function requestsOf(draft: TriggerDraft, every: readonly string[], cap = RUNS_PER_HOUR): TriggerRequest[] {
  const prompt = draft.prompt.trim()
  switch (draft.kind) {
    case 'schedule':
      return [{ kind: 'time', prompt, schedule: scheduleOf(draft.schedule, cap) }]
    case 'github': {
      const repos = draft.repos.length ? draft.repos : every
      return (repos.length ? repos : [undefined]).map((repo) => ({ kind: 'github', prompt, filter: githubFilter(draft.event, draft.branch, repo) }))
    }
    case 'slack':
      return [{ kind: 'slack', prompt, filter: slackFilter(draft.channel, draft.mentions) }]
    case 'linear':
      return [{ kind: 'linear', prompt, filter: linearFilter(draft.event, draft.team) }]
  }
}

const scheduleTitle = (draft: ScheduleDraft) => {
  try {
    return cronWords(checked(draft, Infinity))
  } catch {
    return draft.cron || 'Schedule'
  }
}
const onBranch = (event: GithubEvent, branch: string) => `${GITHUB[event].label}${GITHUB[event].branch && branch.trim() ? ` on ${branch.trim()}` : ''}`
export function draftTitle(draft: TriggerDraft): string {
  if (draft.kind === 'schedule') return scheduleTitle(draft.schedule)
  if (draft.kind === 'github') return onBranch(draft.event, draft.branch)
  return draft.kind === 'slack' ? slackTitle(draft.name || draft.channel, draft.mentions) : linearTitle(draft.event, draft.name || draft.team)
}

/** What is known beside the triggers, to name what they watch. */
export interface Known {
  every: readonly string[]
  channels: readonly Named[]
  teams: readonly Named[]
}
export const KNOWS_NOTHING: Known = { every: [], channels: [], teams: [] }

/** The form for one row. Undefined: the form cannot show it. */
export function draftOf(group: readonly Trigger[], { every, channels, teams }: Known): TriggerDraft | undefined {
  const [first] = group
  if (!first) return undefined
  const { kind, prompt, filter, schedule } = first
  if (kind === 'time') return schedule && { kind: 'schedule', prompt, schedule: draftOfSchedule(schedule) }
  if (kind === 'github') {
    const watch = readGithub(filter)
    const repos = reposOf(group)
    const all = repos.length > 0 && repos.length === every.length && repos.every((repo) => every.includes(repo))
    return watch && { kind, prompt, event: watch.event, branch: watch.branch, repos: all ? [] : repos }
  }
  if (kind === 'slack') {
    const watch = readSlack(filter)
    const channel = watch && isSlackId(watch.channel) ? watch.channel : ''
    return watch && { kind, prompt, channel, name: channels.find(({ id }) => id === channel)?.name ?? '', mentions: watch.mentions }
  }
  if (kind !== 'linear') return undefined
  const watch = readLinear(filter)
  return watch && { kind, prompt, ...watch, name: teams.find(({ id }) => id === watch.team)?.name ?? '' }
}

/** A trigger as it is, for a `PUT` that changes one thing: that replaces all of it. */
export const requestOf = ({ id: _id, nextRunAt: _next, ...request }: Trigger): TriggerRequest => request

export type Write = { kind: 'put'; id: string; trigger: TriggerRequest } | { kind: 'post'; trigger: TriggerRequest } | { kind: 'delete'; id: string }
/** What makes a row's saved triggers into the form's. The settings that the form does not show are kept. */
export function writesOf(group: readonly Trigger[], requests: readonly TriggerRequest[]): Write[] {
  const left = [...group]
  const over = (old: Trigger | undefined, { kind, prompt, schedule, filter }: TriggerRequest): TriggerRequest => ({ ...(old && requestOf(old)), kind, prompt, schedule, filter })
  const [puts, posts]: [Write[], Write[]] = [[], []]
  for (const request of requests) {
    const at = left.findIndex(({ filter }) => text(filter?.repo) === text(request.filter?.repo))
    const [old] = at < 0 ? [] : left.splice(at, 1)
    if (old) puts.push({ kind: 'put', id: old.id, trigger: over(old, request) })
    else posts.push({ kind: 'post', trigger: over(group[0], request) })
  }
  return [...puts, ...posts, ...left.map(({ id }): Write => ({ kind: 'delete', id }))]
}

// ---------- the row ----------

export function titleOf({ kind, filter, schedule }: Trigger, { channels, teams }: Known): string {
  const nameIn = (all: readonly Named[], id: string) => all.find((one) => one.id === id)?.name ?? id
  switch (kind) {
    case 'time':
      return schedule ? scheduleTitle(draftOfSchedule(schedule)) : 'Schedule'
    case 'github': {
      const watch = readGithub(filter)
      return watch ? onBranch(watch.event, watch.branch) : 'A GitHub event'
    }
    case 'slack': {
      const watch = readSlack(filter)
      return watch ? slackTitle(nameIn(channels, watch.channel), watch.mentions) : 'A Slack message'
    }
    case 'linear': {
      const watch = readLinear(filter)
      return watch ? linearTitle(watch.event, nameIn(teams, watch.team)) : 'A Linear event'
    }
    case 'manual':
      return 'Manual'
    case 'webhook':
      return 'A webhook call'
    case 'mention':
      return 'An @-mention'
    default:
      return 'A trigger'
  }
}

/** Why it can never run. */
export function neverLine(trigger: Trigger): string | undefined {
  if (trigger.kind === 'webhook') return "This trigger never runs. Nexus doesn't take webhook calls yet."
  if (trigger.kind === 'manual') return 'This trigger never runs. Message the bot to run it.'
  if (trigger.kind === 'mention') return 'This trigger never runs. Use a Slack trigger on @-mentions.'
  if (trigger.kind === 'slack') {
    const watch = readSlack(trigger.filter)
    return watch && !isSlackId(watch.channel) ? 'This trigger never runs. Open it and pick the channel again.' : undefined
  }
  const old = upgradeOf(trigger)
  return old && 'never' in old ? old.never : undefined
}

/** The zone its times are in, when that is not the reader's: the next run shows in theirs. */
export const zoneOf = ({ schedule }: Trigger, zone = localZone()) => (schedule?.cron && schedule.timezone !== zone ? schedule.timezone.replaceAll('_', ' ') : '')

/** "Next: Wed, Dec 16, 09:00": Gateway's own time first, else from its line. '' when it is off or not known. */
export function nextOf({ enabled, nextRunAt, kind, schedule }: Trigger, now: number, zone = localZone()): string {
  if (!enabled) return ''
  const here = wallOf(now, zone) ?? now
  if (nextRunAt !== undefined) return `Next: ${stamp(wallOf(nextRunAt, zone) ?? nextRunAt, here)}`
  const there = kind === 'time' && schedule ? wallOf(now, schedule.timezone) : undefined
  if (there === undefined) return ''
  try {
    const [run] = nextRuns(checked(draftOfSchedule(schedule!), Infinity), there, 1)
    return run === undefined ? '' : `Next: ${stamp(run, there)}${schedule!.timezone === zone ? '' : ` ${schedule!.timezone}`}`
  } catch {
    return ''
  }
}

export const capOf = (bot: Bot) => bot.runsPerHour ?? RUNS_PER_HOUR
