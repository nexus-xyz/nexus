import type { SessionRow } from '@shared/nexus-kit/protocol/types'

export type Why = 'archived' | 'away' | 'held' | 'person' | 'stopped' | 'reads' | 'folder' | 'gone' | 'removed' | 'ended'

/** Why nothing can be sent to a session. `held`: another app has the sessions of this computer.
 *  `person`: it runs on a stored plan, and this sign-in is not its person's own.
 *  `stopped`: it ran on one, and its person stopped all of those.
 *  `reads`: this app can only read cloud sessions now.
 *  `folder`: its worktree is gone, or is the installed app's and this engine does not work in it (src/host/carry).
 *  `gone`: it worked in a folder of the installed app, which is not there any more.
 *  `removed`: its agent was the person's own, and they removed it.
 *  `ended`: it is over in the cloud (models/sessions/over.ts), whatever its machine does. */
export function whyClosed(row: SessionRow | undefined, held: boolean, personOnly = false, planStopped = false, readOnly = false, removed = false, ended = false): Why | undefined {
  if (!row) return undefined
  if (readOnly) return 'reads'
  if (row.where.online === false && !ended) return 'away'
  if (held && row.where.kind === 'local' && row.where.online == null) return 'held'
  if (personOnly) return 'person'
  if (planStopped) return 'stopped'
  if (removed) return 'removed'
  // Before archived: restoring it would not open it.
  if (ended) return 'ended'
  if (row.archived) return 'archived'
  const worktree = row.details?.worktree
  // Both words: the folder is not on the disk. An engine from before `borrowed` says `removed` of one that is there too.
  if (worktree?.removed) return worktree.borrowed ? 'gone' : 'folder'
  return undefined
}

/** Nexus itself keeps what was said: it cannot go back to before a message, nor be copied. Nor can an agent of the
 *  person's own. */
export const onlyGoesOn = (row: SessionRow | undefined) => row?.agent === 'nexus' || !!row?.customAgent
/** Whether what was said can be taken back. The engine refuses while the agent or its commands still run. */
export const canGoBack = (row: SessionRow | undefined, held: boolean, running: boolean, personOnly = false, planStopped = false, readOnly = false, ended = false) => !!row && !onlyGoesOn(row) && !running && !row.background && !whyClosed(row, held, personOnly, planStopped, readOnly, false, ended)
