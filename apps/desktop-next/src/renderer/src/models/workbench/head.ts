import { useQuery } from '@tanstack/react-query'
import type { Blame } from '@shared/contract/code'
import { call, platform } from '@/services/platform'
import { inSession } from '../change'
import { useServerOf } from '../sessions'
import { undone } from './discard'
import { type FileContent } from './files'
import { isProjectPlace } from './place'
import { offers } from './server'

// What the last commit holds of a file, and who wrote it.

/** The text of the last commit. '' for a new file, null when it cannot be said, undefined while it is asked. */
export function useHeadText(place: string, path: string, file: FileContent | undefined): string | null | undefined {
  const text = file?.cut ? undefined : file?.text
  return useQuery({
    // By what is on the disk: the answer is the difference between the two.
    queryKey: ['workbench', place, 'files', 'head', path, file?.sha256],
    queryFn: async () => {
      const { file: change, hunks } = await inSession(place, 'getSessionDiff', { path, against: { kind: 'head' } })
      if (!change) return text!
      if (change.binary) return null
      return change.status === 'added' ? '' : undone(text!, hunks)
    },
    enabled: text !== undefined && !path.startsWith('/') && !isProjectPlace(place) && offers(place, 'workspace'),
    staleTime: 2_000,
    // Back from the person's own terminal, where they may have committed.
    refetchOnWindowFocus: true,
    retry: false,
  }).data
}

/** The folder is on this computer, where programs of the person can read it. */
export const useIsHere = (place: string) => useServerOf(place) === 'local' && platform().has.localEngine

/** Who wrote each line of the last commit. Null: git does not say. */
export function useBlame(place: string, path: string, head: string | null | undefined): Blame | null | undefined {
  const here = useIsHere(place)
  return useQuery({
    queryKey: ['workbench', place, 'files', 'blame', path, head?.length],
    queryFn: () => call('code.blame', { place, path }),
    enabled: here && typeof head === 'string' && !path.startsWith('/'),
    staleTime: 2_000,
    refetchOnWindowFocus: true,
    retry: false,
  }).data
}
