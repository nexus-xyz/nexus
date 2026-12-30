import type { Project } from '@shared/nexus-kit/protocol/types'
import type { Arrangement } from '@shared/view-models'
import type { CoreServerName } from '@/services/core'

export type ListedProject = Project & { server: CoreServerName }
type Shared = { id: string; repos: readonly { name: string }[] }

/** Only visible projects participate. An explicit link never falls back to another project with the same repository. */
export function joinProjects(projects: readonly ListedProject[], shared: readonly Shared[], choices: Readonly<Record<string, string | undefined>> = {}) {
  const cloud = new Map(projects.filter((p) => p.server === 'cloud').map((p) => [p.id, p]))
  const owners = new Map<string, Set<string>>()
  for (const { id, repos } of shared) {
    for (const { name } of repos) {
      const key = 'github.com/' + name.toLowerCase()
      const ids = owners.get(key) ?? new Set<string>()
      owners.set(key, ids.add(id))
    }
  }
  const candidates = new Map<string, ListedProject[]>()
  const aliases = new Map<string, string>()
  for (const folder of projects) {
    if (folder.server !== 'local' || folder.archived) continue
    const matches = new Set(folder.repositories?.flatMap((key) => [...(owners.get(key.toLowerCase()) ?? [])]))
    const possible = [...(folder.cloud ? [folder.cloud] : matches)].filter((id) => cloud.has(id) && (!folder.org || folder.org === cloud.get(id)?.org))
    const chosen = possible.find((id) => choices[id] === folder.id)
    for (const id of chosen ? [chosen] : possible) candidates.set(id, [...(candidates.get(id) ?? []), folder])
    const id = chosen || folder.cloud || (matches.size === 1 ? [...matches][0] : undefined)
    const project = id && cloud.get(id)
    if (project && (!folder.org || folder.org === project.org)) aliases.set(folder.id, project.id)
  }
  return { candidates, aliases, visible: aliases.size ? projects.filter(({ id }) => !aliases.has(id)) : projects }
}

/** Trust belongs to a local folder. A possible match that still has its own sidebar row stays separate. */
export function localFolders(project: string, { projects, joined }: { projects: readonly ListedProject[]; joined: ReturnType<typeof joinProjects> }) {
  return projects.filter(({ id, server }) => server === 'local' && (id === project || joined.aliases.get(id) === project))
}

/** Keep the original arrangement on disk. A project's own drag order takes precedence over its folders' orders. */
export function together(a: Arrangement, aliases: ReadonlyMap<string, string>): Arrangement {
  if (!aliases.size) return a
  const project = (id: string) => aliases.get(id) ?? id
  const key = (k: string) => k.startsWith('gw:') ? 'gw:' + project(k.slice(3)) : k
  const distinct = (items: string[]) => [...new Set(items)]
  const sessionOrder = { ...a.sessionOrder }
  for (const [k, rows] of Object.entries(a.sessionOrder)) {
    const group = key(k)
    if (group !== k) sessionOrder[group] = distinct([...(sessionOrder[group] ?? []), ...rows])
  }
  return { ...a, sessionOrder, groupOrder: distinct(a.groupOrder.map(key)), pinnedProjects: distinct(a.pinnedProjects.map(project)) }
}
