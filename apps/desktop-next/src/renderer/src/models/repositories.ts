import { useQuery } from '@tanstack/react-query'
import type { LinkedRepo } from '@shared/rest/projects'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { kept } from './kept'
import { readCloudProjects } from './sessions'
import { codeOf } from './workbench/server'

// A repository on GitHub that is in no project yet: picked, the first session makes one, and runs in the cloud.

/** "web" of "acme/web": what its project is called. */
export const nameOf = (repo: LinkedRepo) => repo.name.split('/').at(-1) || repo.name

/** The linked repositories that no project has yet. `taken`: the keys of those in a project of the cloud, which only
 *  Gateway's own list tells. A project of this computer names its repositories itself. */
export const freeRepos = (repos: readonly LinkedRepo[], taken: readonly string[], projects: readonly { repositories?: string[] }[]) => {
  const here = new Set(projects.flatMap(({ repositories = [] }) => repositories.map((one) => one.toLowerCase())))
  return repos.filter(({ key, name }) => !taken.includes(key) && !here.has(`github.com/${name}`.toLowerCase()))
}

interface Linked { linked: LinkedRepo[]; taken: string[] }
/** `known`: what was read before. Without word of the projects the repositories still come: `projectOf` looks again for a
 *  project before it makes one. */
export async function readLinked(known: Linked | undefined): Promise<Linked> {
  const [linked, taken] = await Promise.all([
    call('projects.linkedRepos'),
    call('projects.all').then((all) => all.flatMap(({ repos }) => repos.map(({ key }) => key)), () => known?.taken ?? []),
  ])
  return { linked, taken }
}

/** What becomes of a repository that is picked: a session in the cloud, or a copy on this computer, where the cloud does
 *  not take the organization yet. A connection that is down changes nothing: what is listed stays. */
export const repoGoes = (signedIn: boolean, notYet: boolean, localEngine: boolean) => (!signedIn ? undefined : notYet && localEngine ? 'here' : 'cloud')

const KEY = ['free-repos']
/** Those that Nexus may read for this person, without the ones that are in a project. What was read stays while it is
 *  read again, and after a read that failed. `goes`: for a copy here, one in a project of the cloud counts too, because
 *  that project is not listed then. */
export function useFreeRepos(enabled: boolean, projects: readonly { repositories?: string[] }[], goes: 'here' | 'cloud' = 'cloud') {
  const { data, isError, isPending, refetch } = useQuery({
    queryKey: KEY,
    queryFn: () => readLinked(queryClient.getQueryData<Linked>(KEY)),
    retry: false,
    refetchOnMount: 'always',
    gcTime: Infinity,
    enabled,
  })
  return { repos: data ? freeRepos(data.linked, goes === 'here' ? [] : data.taken, projects) : [], linked: data?.linked.length, isError: isError && !data, isPending, refetch }
}

/** The repository that the next session is for. It has no project until that is sent: looking around leaves nothing
 *  behind. `project`: the one that was made for it since. */
const usePicked = kept<LinkedRepo & { project?: string }>('picked-repository')
export const usePickedRepository = () => usePicked((s) => s.home)
export const pickRepository = (repo: (LinkedRepo & { project?: string }) | undefined) => (repo || usePicked.getState().home) && usePicked.put('home', repo)

/** The projects that were made and have no repository yet, by the repository's key. */
const half = new Map<string, string>()
/** Repositories whose project was asked for, with no answer: it may be there, empty. */
const unsure = new Set<string>()
/** Those under way: asked twice, it is one project. */
const underWay = new Map<string, Promise<string>>()

/** The project of a repository. Makes it, the person's own, unless there is one by now, and answers its id. */
export function projectOf(repo: LinkedRepo, personal: boolean): Promise<string> {
  const now = underWay.get(repo.key) ?? make(repo, personal).finally(() => underWay.delete(repo.key))
  underWay.set(repo.key, now)
  return now
}

async function make(repo: LinkedRepo, personal: boolean): Promise<string> {
  const create = async (name: string) => (await call('projects.create', { name, personal: !personal })).id
  // It may have been picked a while ago, and somebody made one since.
  const all = await call('projects.all')
  const there = all.find(({ repos }) => repos.some(({ key }) => key === repo.key))
  if (there) return there.id
  const left = unsure.has(repo.key) ? all.find((one) => one.name === nameOf(repo) && one.repos.length === 0 && one.admin && (personal || one.personal))?.id : undefined
  unsure.add(repo.key)
  // Another project may have the short name: then the owner is in it.
  const project = half.get(repo.key) ?? left ?? (await create(nameOf(repo)).catch((error: unknown) => {
    if (codeOf(error) === 'name_taken') return create(repo.name)
    // A refusal made nothing.
    if (codeOf(error)) unsure.delete(repo.key)
    throw error
  }))
  half.set(repo.key, project)
  try {
    await call('projects.setRepo', { project, repo: repo.key })
  } catch (error) {
    // No empty project stays behind. Where that fails too, the next try goes on with it.
    await call('projects.delete', { project }).then(() => (half.delete(repo.key), unsure.delete(repo.key)), () => {})
    throw error
  }
  half.delete(repo.key)
  unsure.delete(repo.key)
  await Promise.all([readCloudProjects(), queryClient.invalidateQueries({ queryKey: KEY })])
  return project
}
