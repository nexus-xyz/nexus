import { useQuery } from '@tanstack/react-query'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { call } from '@/services/platform'
import { canDelete, isReadOnly, knownSession } from './sessions'

/** What a server that is only read says with the row (src/shared/cloud-read). */
export const saysDelete = (row: SessionRow | undefined) => (row as { canDelete?: boolean } | undefined)?.canDelete === true

/** Whether the session can be deleted at all, by its server's word where that counts. */
export const deletes = (session: string | undefined): boolean => {
  const row = session ? knownSession(session)?.row : undefined
  return canDelete(row) && (!isReadOnly(session!) || saysDelete(row))
}

const PATIENCE = 8_000
const ask = (session: string) => {
  let timer: ReturnType<typeof setTimeout> | undefined
  const late = new Promise<null>((resolve) => (timer = setTimeout(() => resolve(null), PATIENCE)))
  return Promise.race([call('sessionDelete.can', { session }).catch(() => null), late]).finally(() => clearTimeout(timer))
}

/**
 * Whether a copy of the history stays on the server when these sessions are deleted: true unless the server says that it
 * deletes everything. That is about the server, so one cloud session of them is asked about.
 */
export function useCopyStays(sessions: readonly string[]): { asking: boolean; stays: boolean } {
  const session = sessions.find((id) => {
    const known = knownSession(id)
    return known?.server === 'cloud' && known.row.where.kind === 'cloud' && known.row.kind !== 'chat' && known.row.agent !== 'nexus'
  })
  const said = saysDelete(session ? knownSession(session)?.row : undefined)
  const { data, isPending } = useQuery({ queryKey: ['full-delete', session], queryFn: () => ask(session!), enabled: !!session && !said, gcTime: 0, staleTime: 0, retry: false })
  if (!session || said) return { asking: false, stays: false }
  return { asking: isPending, stays: data !== true }
}
