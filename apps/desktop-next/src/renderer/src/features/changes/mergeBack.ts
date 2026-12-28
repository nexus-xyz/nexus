import type { SessionGit, SessionRow } from '@shared/nexus-kit/protocol/types'
import { useIsOlder } from '@/models/older'
import { offers } from '@/models/workbench/server'

/** The branch the session's own was made from, which gets its work. The merge is local, so `origin/main` is `main`. */
export const mergeTarget = (git: SessionGit) => git.base?.name.replace(/^origin\//, '')

/**
 * Whether the server can merge the session's branch back: a session with no parent, in a worktree of its own. One in the
 * project's folder has no branch of its own, and one that reviews a pull request has somebody else's.
 */
export function canMergeBack(row: SessionRow | undefined, git: SessionGit): boolean {
  const into = mergeTarget(git)
  return !!row && row.kind === 'code' && !row.parent && !row.details?.review && !!git.branch && !!into && into !== git.branch
}

/** A machine can lack the merge though its server offers it (models/older). */
export function useOffersMergeBack(session: string) {
  const older = useIsOlder(session, 'finishSession.merge')
  return !older && offers(session, 'mergeBack')
}
