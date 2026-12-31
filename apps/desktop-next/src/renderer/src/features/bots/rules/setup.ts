import type { Proposal, SetupChange, SetupPreview, Trigger } from '@shared/rest/bots'
import { parseCron, stamp, wallOf } from './cron'
import { groupsOf, type Known, readGithub, readLinear, readSlack, reposOf, titleOf, zoneOf } from './triggers'

// What a bot proposes to change of itself, in the words of its page. The person says yes to these lines, so what this
// app has no words for shows as it is.

export interface SetupLine {
  kind: Trigger['kind'] | 'projects'
  words: string
  /** What the bot does then. */
  detail?: string
  /** It goes away. */
  gone?: boolean
  /** The places in `SetupChange.add` of the triggers it stands for. */
  added?: number[]
  /** A schedule that runs more than once every day: how many times, the cost the owner pays. */
  perDay?: number
}

/** How many times a day the schedule `cron` runs, when it runs more than once on every day. Else undefined: its dates
 * then say more than a count. */
export function runsPerDay(cron: string): number | undefined {
  try {
    const { fields, sets } = parseCron(cron)
    if (fields.slice(2).some((field) => field !== '*')) return undefined
    const count = sets[0]!.length * sets[1]!.length
    return count > 1 ? count : undefined
  } catch {
    return undefined
  }
}

const known = ({ kind, filter }: Trigger) => kind === 'time' || !filter || !!(kind === 'github' ? readGithub(filter) : kind === 'slack' ? readSlack(filter) : kind === 'linear' && readLinear(filter))

const inZone = (add: Trigger[], zone: string) => add.map((one): Trigger => (one.schedule && !one.schedule.timezone ? { ...one, schedule: { ...one.schedule, timezone: zone } } : one))

/** An inline preview cannot know the person's zone when the schedule leaves it out. */
export function previewOf({ state, change, preview }: Pick<Proposal, 'state' | 'change' | 'preview'>, zone: string) {
  if (state !== 'open' || !change.add.some(({ schedule }) => schedule && !schedule.timezone)) return { change, preview }
  return { change: { ...change, add: inZone(change.add, zone) }, preview: undefined }
}

/** `before`: the triggers it has. `zone`: the person's, which a schedule that names none is in. */
export function linesOf({ projects, add, remove }: Pick<SetupChange, 'projects' | 'add' | 'remove'>, before: readonly Trigger[], names: Known, project: (id: string) => string, zone: string): SetupLine[] {
  const zoned = inZone(add, zone)
  return [
    ...groupsOf(zoned).map((group): SetupLine => {
      const [first] = group as [Trigger, ...Trigger[]]
      const [repos, other] = [reposOf(group), zoneOf(first, zone)]
      const perDay = group.length === 1 && first.schedule?.cron ? runsPerDay(first.schedule.cron) : undefined
      return { kind: first.kind, words: [titleOf(first, names) + (other && ` (${other})`), repos.join(', '), known(first) ? '' : JSON.stringify(first.filter)].filter(Boolean).join(' · '), detail: first.prompt, added: group.map((one) => zoned.indexOf(one)), ...(perDay !== undefined && { perDay }) }
    }),
    ...remove.map((id): SetupLine => {
      const old = before.find((one) => one.id === id)
      return { kind: old?.kind ?? 'unknown', words: old ? titleOf(old, names) : 'A trigger', gone: true }
    }),
    ...(projects ? [{ kind: 'projects' as const, words: projects.length ? `Works in ${projects.map(project).join(', ')}` : 'Works in no project' }] : []),
  ]
}

/** What a preview says of one line: when a schedule fires next, or which recent events a trigger would have taken. */
export interface PreviewWords {
  /** The next times, in the person's zone. */
  next: string[]
  recent: { when: string; summary: string }[]
  /** Why there is nothing recent. */
  none?: string
  /** How many times a day it runs. `next` then holds only the first run: a list of the same hour says nothing more. */
  perDay?: number
}
const MOST = 3
const NONE = { no_recent_events: 'No matching events in the last 7 days', events_not_kept: "Can't show past events. The trigger still works.", unknown: 'No recent events to show' }

/** `zone`: the person's, which the times are shown in. `perDay`: the line's (`SetupLine.perDay`). Undefined: the preview
 * says nothing of these triggers. */
export function previewWords(preview: SetupPreview | undefined, added: readonly number[] | undefined, zone: string, now: number, perDay?: number): PreviewWords | undefined {
  const mine = preview?.triggers.filter(({ index }) => added?.includes(index)) ?? []
  if (!mine.length) return undefined
  const wall = (at: number) => wallOf(at, zone) ?? at
  const today = wall(now)
  const next = [...new Set(mine.flatMap(({ nextRuns }) => nextRuns))].sort((a, b) => a - b).slice(0, MOST)
  const recent = mine
    .flatMap(({ events }) => events)
    .sort((a, b) => b.at - a.at)
    .slice(0, MOST)
    .map(({ at, summary }) => ({ when: stamp(wall(at), today), summary }))
  const events = mine.some(({ kind }) => kind !== 'time')
  if (!next.length && !events) return undefined
  const compact = perDay !== undefined && next.length > 0
  return { next: (compact ? next.slice(0, 1) : next).map((at) => stamp(wall(at), today)), recent, none: events && !recent.length ? NONE[mine.find(({ reason }) => reason)?.reason ?? 'unknown'] : undefined, ...(compact && { perDay }) }
}

/** Whether the person can still take back a change that is in force: one they accepted, or one the bot applied. */
export const undoable = ({ state, undoUntil }: Pick<Proposal, 'state' | 'undoUntil'>, now: number) => (state === 'accepted' || state === 'applied') && undoUntil !== undefined && now < undoUntil

const REFUSED: Record<string, string> = {
  bot_setup_changed: 'The setup changed since. Ask the bot again.',
  bot_setup_replaced: 'The bot proposed something newer.',
  bot_setup_decided: 'This proposal was already answered.',
  bot_setup_undo_expired: 'The time to undo this ended.',
  bots_person_only: 'Only a person can answer this, signed in as themselves.',
  bot_setup_off: 'Setup by talking is off for this bot.',
  bot_name_taken: 'You have a bot with this name.',
}
/** Why Gateway refused a yes, a no or an undo, in plain words. Undefined: a code this app does not know. */
export const setupRefusal = (error: unknown) => {
  const code = (error as { code?: unknown } | null)?.code
  return typeof code === 'string' && Object.hasOwn(REFUSED, code) ? REFUSED[code] : undefined
}

const DAY = 86_400_000
/** The new bots that the Nexus page shows: those that wait, and those decided in the last day. */
export const recentNewBots = <T extends { state: string; settledAt?: number }>(all: readonly T[], now: number) => all.filter(({ state, settledAt }) => state === 'open' || (settledAt !== undefined && now - settledAt < DAY))
