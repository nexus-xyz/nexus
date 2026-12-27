import { useQueries } from '@tanstack/react-query'
import type { SessionGit } from '@shared/nexus-kit/protocol/types'
import { isReadOnly, knownSession } from './sessions'
import { inSession } from './change'

// Deleting a cloud session deletes its machine, with whatever is only there. An older Gateway
// does not check or ask, so the app does. The check wakes no machine: one that sleeps cannot be checked.

/** `unknown`: the machine answered, and git there has nothing to count against. `silent`: it did not answer. */
export type Work = 'pushed' | 'uncommitted' | 'unpushed' | 'unknown' | 'asleep' | 'silent'

/** Whether everything in the folder is on GitHub too, as far as git there knows. */
export function workIn(git: SessionGit): Work {
  if (git.uncommitted?.files || git.repositories?.some((one) => one.uncommitted?.files)) return 'uncommitted'
  if (!git.repository) return git.repositories?.length === 0 ? 'pushed' : 'unknown'
  // A branch that was never pushed has work only when it went past where it started.
  const ahead = (git.upstream ?? git.base)?.ahead
  return ahead === undefined ? 'unknown' : ahead > 0 ? 'unpushed' : 'pushed'
}

const PATIENCE = 8_000

async function check(session: string): Promise<Work> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const late = new Promise<Work>((resolve) => (timer = setTimeout(() => resolve('silent'), PATIENCE)))
  const read = inSession(session, 'getSessionGit', {}).then(workIn, (error: { code?: string }) => (error.code === 'host_offline' ? 'asleep' : 'silent'))
  return Promise.race([read, late]).finally(() => clearTimeout(timer))
}

/** The sessions of these that have a cloud machine: those a delete takes it from. One that can only be read has no way to
 *  look, and Gateway asks about it. */
const withMachine = (sessions: readonly string[]) => sessions.filter((id) => !isReadOnly(id) && knownSession(id)?.row.where.kind === 'cloud' && knownSession(id)?.row.kind !== 'chat')

export interface Unsure {
  session: string
  work: Exclude<Work, 'pushed'>
}

/** Looks for work that only the machines of these sessions have, for a question before they go. `unsure`: those that have
 *  some, or that could not be checked. */
export function useUnpushed(sessions: readonly string[]): { checking: boolean; unsure: Unsure[] } {
  const asked = withMachine(sessions)
  return useQueries({
    queries: asked.map((session) => ({ queryKey: ['unpushed', session], queryFn: () => check(session), gcTime: 0, staleTime: 0, retry: false })),
    combine: (all) => ({
      checking: all.some(({ isPending }) => isPending),
      unsure: all.flatMap(({ data }, at) => (data && data !== 'pushed' ? [{ session: asked[at]!, work: data }] : [])),
    }),
  })
}
