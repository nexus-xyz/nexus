import type { SetupChange, Trigger } from '@shared/rest/bots'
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
}

const known = ({ kind, filter }: Trigger) => kind === 'time' || !filter || !!(kind === 'github' ? readGithub(filter) : kind === 'slack' ? readSlack(filter) : kind === 'linear' && readLinear(filter))

/** `before`: the triggers it has. `zone`: the person's, which a schedule that names none is in. */
export function linesOf({ projects, add, remove }: Pick<SetupChange, 'projects' | 'add' | 'remove'>, before: readonly Trigger[], names: Known, project: (id: string) => string, zone: string): SetupLine[] {
  const zoned = add.map((one): Trigger => (one.schedule && !one.schedule.timezone ? { ...one, schedule: { ...one.schedule, timezone: zone } } : one))
  return [
    ...groupsOf(zoned).map((group): SetupLine => {
      const [first] = group as [Trigger, ...Trigger[]]
      const [repos, other] = [reposOf(group), zoneOf(first, zone)]
      return { kind: first.kind, words: [titleOf(first, names) + (other && ` (${other})`), repos.join(', '), known(first) ? '' : JSON.stringify(first.filter)].filter(Boolean).join(' · '), detail: first.prompt }
    }),
    ...remove.map((id): SetupLine => {
      const old = before.find((one) => one.id === id)
      return { kind: old?.kind ?? 'unknown', words: old ? titleOf(old, names) : 'A trigger', gone: true }
    }),
    ...(projects ? [{ kind: 'projects' as const, words: projects.length ? `Works in ${projects.map(project).join(', ')}` : 'Works in no project' }] : []),
  ]
}
