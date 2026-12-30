import { useQuery } from '@tanstack/react-query'
import type { BoardInfo } from '@shared/rest/board'
import { useSignedIn } from '@/models/account'
import { scopedStore } from '@/models/scope'
import { call } from '@/services/platform'
import type { Marks } from './unread'

/** The person's board, or null when there are no channels for them. Undefined until it is known. */
export function useBoard(): BoardInfo | null | undefined {
  const signedIn = useSignedIn() !== null
  const query = useQuery({ queryKey: ['board', 'open'], queryFn: () => call('board.open'), enabled: signedIn, staleTime: 300_000 })
  return signedIn ? query.data : null
}

export const useMarks = scopedStore<Marks>(() => ({ paths: [] }))
