import { Suspense } from 'react'
import { part } from '@/models/registry'
import { useServerOf, useSessionRow } from '@/models/sessions'
import { Branch } from './Branch'

/** Loaded with the first session that reads its folder: one in the cloud never does. */
const ReadBranch = part(() => import('./ReadBranch').then((m) => m.ReadBranch))

/** The branch that a session works on, in the tray of its message box. */
export function WorksOn({ session }: { session: string }) {
  const worktree = useSessionRow(session)?.details?.worktree
  const server = useServerOf(session)
  if (worktree) return worktree.removed ? null : <Branch session={session} name={worktree.branch} own />
  // A machine in the cloud is not woken to ask it.
  return server === 'local' ? (
    <Suspense>
      <ReadBranch session={session} />
    </Suspense>
  ) : null
}
