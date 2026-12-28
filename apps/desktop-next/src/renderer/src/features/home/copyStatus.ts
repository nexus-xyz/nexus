import type { ProjectClone, SessionRow } from '@shared/nexus-kit/protocol/types'

export function progress(clone?: ProjectClone) {
  const repo = clone?.repositories?.find(({ state }) => state === 'running')?.source
  return [repo || 'Downloading project', clone?.stage, clone?.percent != null && `${clone.percent}%`].filter(Boolean).join(' · ')
}

export function inUse(rows: Iterable<{ row: Pick<SessionRow, 'busy' | 'project' | 'details' | 'where'> }>, folder: string) {
  for (const { row } of rows) if (row.project === folder && row.where.kind === 'local' && row.busy && !row.details?.worktree) return true
  return false
}
