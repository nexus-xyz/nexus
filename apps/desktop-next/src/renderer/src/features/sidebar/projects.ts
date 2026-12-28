import type { UpdateProjectArgs } from '@shared/nexus-kit/protocol/types'
import { failed } from '@/models/notices'
import { readProjects, useLists } from '@/models/sessions'
import { ask } from '@/models/change'

// What the person can do to a project of this computer. Gateway's projects are managed on their own page.

export const localProject = (project: string) => useLists.getState().projects.find(({ id }) => id === project)?.server === 'local'

async function update(project: string, change: Omit<UpdateProjectArgs, 'project' | 'idempotencyKey'>, what: string) {
  try {
    await ask('local', 'updateProject', { project, ...change })
    await readProjects()
    return true
  } catch (error) {
    failed(what)(error)
    return false
  }
}

export const renameProject = (project: string, name: string) => update(project, { name }, "Couldn't rename the project")
export const archiveProject = (project: string, archived: boolean) => update(project, { archived }, "Couldn't archive the project")

export async function removeProject(project: string) {
  await ask('local', 'removeProject', { project })
  await readProjects()
}
