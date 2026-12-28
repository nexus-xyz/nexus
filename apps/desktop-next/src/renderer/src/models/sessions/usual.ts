import type { ResolveSessionStartAnswer, StartIntent } from '@shared/nexus-kit/protocol/types'
import type { CoreServerName } from '@/services/core'
import { kept } from '../kept'
import { askStart } from './place'

// What the person picked last starts their next session: the agent, its model, effort and permissions, and whether it
// works in a copy of its own. The engine leaves this to the app. It only fills in what nobody else chose: a project's or
// an organization's own choice wins, and so does what the person picks now.

export type Picked = Partial<Pick<StartIntent, 'agent' | 'model' | 'effort' | 'mode' | 'worktree'>>
/** `last`: the agent and the worktree. Every agent has an entry of its own for the rest. */
const useUsual = kept<Picked>('usual-start')
const entry = (agent: string) => `agent:${agent}`

type Asked = Omit<StartIntent, 'text'> & { project: string; text: string }
const has = (choices: readonly { value: string }[], value: string) => choices.some((one) => one.value === value)

/** Of what is kept, what still counts for `answer`. A field that `asked` names was picked now, also when it is empty. */
export function usualFor({ start, choices }: ResolveSessionStartAnswer, asked: Partial<StartIntent>, own: Picked = {}): Picked {
  const free = (field: 'model' | 'effort' | 'mode' | 'worktree') => !(field in asked) && start[field].from === 'default' && own[field] != null
  const model = free('model') && has(choices.model, own.model!) ? { model: own.model } : {}
  return {
    ...model,
    // An effort was picked for its model, so it does not go along to another.
    ...(free('effort') && (model.model ?? start.model.value ?? null) === (own.model ?? null) && (model.model || has(choices.effort, own.effort!)) && { effort: own.effort }),
    ...(free('mode') && has(choices.mode, own.mode!) && { mode: own.mode }),
    // A review and a branch to start from have a worktree of their own.
    ...(free('worktree') && !asked.review && !asked.base && choices.worktree.includes(own.worktree!) && own.worktree !== start.worktree.value && { worktree: own.worktree }),
  }
}

/** What a session would start with, with the person's usual choices in it. `usual`: what the start must say for that. */
export async function askUsual(server: CoreServerName, asked: Asked): Promise<ResolveSessionStartAnswer & { usual: Picked }> {
  let answer = await askStart(server, asked)
  let usual: Picked = {}
  const { last } = useUsual.getState()
  if (last?.agent && !('agent' in asked) && answer.start.agent.from === 'default' && answer.start.agent.value !== last.agent && has(answer.choices.agent, last.agent)) {
    usual = { agent: last.agent }
    answer = await askStart(server, { ...asked, ...usual })
  }
  const agent = answer.start.agent.value
  const local = server === 'local' && asked.where?.kind === 'local' && answer.start.where.value.kind === 'local'
  const more = usualFor(answer, asked, { ...(agent ? useUsual.getState()[entry(agent)] : undefined), worktree: local ? undefined : last?.worktree })
  if (local && !asked.review && !asked.base && asked.worktree == null && answer.start.worktree.value && ['default', 'person'].includes(answer.start.worktree.from) && answer.choices.worktree.includes(false)) more.worktree = false
  if (Object.keys(more).length === 0) return { ...answer, usual }
  try {
    return { ...(await askStart(server, { ...asked, ...usual, ...more })), usual: { ...usual, ...more } }
  } catch {
    // What was usual is refused here now, such as an effort that the model lost. The start stays possible without it.
    return { ...answer, usual }
  }
}

/** A session started so. `chosen`: what the person picked for it, with empty for "back to the default". */
export function keepUsual({ start }: ResolveSessionStartAnswer, chosen: Partial<StartIntent>) {
  const agent = start.agent.value
  if (!agent) return
  const { last, [entry(agent)]: own } = useUsual.getState()
  const taken = (field: 'model' | 'effort' | 'mode', before: string | null | undefined) => (start[field].from === 'asked' ? start[field].value : field in chosen ? undefined : before) ?? undefined
  useUsual.putAll({
    last: { agent: start.agent.from === 'asked' ? agent : last?.agent, worktree: chosen.review ? last?.worktree : (chosen.worktree ?? last?.worktree) },
    [entry(agent)]: { model: taken('model', own?.model), effort: taken('effort', own?.effort), mode: taken('mode', own?.mode) },
  })
}
