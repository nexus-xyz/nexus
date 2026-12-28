import { useQuery } from '@tanstack/react-query'
import { useSyncExternalStore } from 'react'
import type { CloudNotes, CreateSessionArgs } from '@shared/nexus-kit/protocol/types'
import { core } from '@/services/core'
import { call, platform } from '@/services/platform'
import { ask } from '../change'

// The notes that agents share on this computer, for a new cloud session on the same repository. The engine picks them,
// and a server with the `startNotes` feature takes them with the start. New session says that they go, before they do.
// They are read again for each start, and only the repository is kept here: no note is.

const can = () => platform().has.localEngine && !!core('cloud').hello()?.features?.includes('startNotes') && !!core('local').hello()?.features?.includes('sharedMemory')
const onStatus = (changed: () => void) => {
  const stops = [core('cloud').statusChanges(changed), core('local').statusChanges(changed)]
  return () => stops.forEach((stop) => stop())
}

const read = (repository: string): Promise<CloudNotes> => ask('local', 'readNotesForCloud', { repository })
/** `acme/web`, of a project in the cloud: its list of projects does not name it. */
const repositoryOf = async (project: string) => (await call('projects.get', { project })).repos[0]?.name

export interface Going {
  /** The repository that they are about: what a start keeps. */
  repository: string
  count: number
  leftOut: number
}
/** What would go with a start. Undefined: nothing, or nobody knows. `of`: undefined asks nothing. */
export function useCloudNotes(of: { project?: string; name?: string } | undefined): Going | undefined {
  const offered = useSyncExternalStore(onStatus, can)
  const { data, isError } = useQuery({
    queryKey: ['cloud-notes', of?.name, of?.project],
    enabled: offered && !!(of?.name ?? of?.project),
    retry: false,
    refetchOnMount: 'always',
    refetchOnWindowFocus: 'always',
    queryFn: async () => {
      const name = of!.name ?? (await repositoryOf(of!.project!))
      if (!name) return null
      const repository = `https://github.com/${name}`
      const { notes, leftOut = 0 } = await read(repository)
      return notes.length ? { repository, count: notes.length, leftOut } : null
    },
  })
  return offered && !isError ? (data ?? undefined) : undefined
}

/** A start waits no longer than this for them, in ms. */
const LONGEST = 3_000
/** For a start that said so. Notes never stop one: without an answer it goes without them. */
export async function notesFor(repository: string): Promise<Pick<CreateSessionArgs, 'notes'>> {
  if (!can()) return {}
  let timer: ReturnType<typeof setTimeout> | undefined
  const late = new Promise<undefined>((done) => (timer = setTimeout(() => done(undefined), LONGEST)))
  const notes = await Promise.race([read(repository).catch(() => undefined), late])
  clearTimeout(timer)
  return notes?.notes.length ? { notes } : {}
}
export const refusesNotes = (error: unknown) => (error as { error?: { param?: string | null } }).error?.param === 'notes'
