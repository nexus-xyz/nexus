import type { Place, ResolveSessionStartAnswer } from '@shared/nexus-kit/protocol/types'
import { core, type CoreServerName } from '@/services/core'
import { platform } from '@/services/platform'

// Where a session may start. In a browser there is no engine beside the page, so "this computer" is no place there: a
// session starts in the cloud, also when the person's own habit on their computer says otherwise.

type StartArgs = { project: string; text: string; where?: Place | null }

/** The cloud with no project: its session gets a machine with an empty folder. Its id is empty, as in the kept words of a start. */
export const CLOUD_ALONE = { id: '', server: 'cloud' } as const
/** A server takes null for no project, and an empty name for a mistake. */
export const projectOrNone = (project: string | null | undefined) => project || null

/** `args` with a place that this app can start in. A place that was picked stays. */
export const placed = <A extends { where?: Place | null }>(args: A): A => (platform().has.localEngine || args.where ? args : { ...args, where: { kind: 'cloud' } })

const AUTO = 'auto'
/** Nobody chose what the agent may do: not the person, the project or the organization. Then it is Auto, where the agent has
 *  it. Else it stays what the agent does by itself. Nothing freer is ever picked here. */
export const withAuto = (answer: ResolveSessionStartAnswer): ResolveSessionStartAnswer =>
  answer.start.mode.from === 'default' && answer.choices.mode.some(({ value }) => value === AUTO) ? { ...answer, start: { ...answer.start, mode: { value: AUTO, from: 'default' } } } : answer
/** What a start must say so that this holds: a server fills in its own usual one. */
export const autoOf = (answer: ResolveSessionStartAnswer | undefined) => (answer?.start.mode.from === 'default' && answer.start.mode.value === AUTO ? { mode: AUTO } : {})

/** What a session would start with, and what else can be chosen from here. */
export async function askStart(server: CoreServerName, args: StartArgs): Promise<ResolveSessionStartAnswer> {
  const answer = withAuto(await core(server).call('resolveSessionStart', { ...placed(args), project: projectOrNone(args.project) }))
  if (platform().has.localEngine) return answer
  return { ...answer, choices: { ...answer.choices, where: answer.choices.where.filter(({ value }) => value.kind !== 'local') } }
}
