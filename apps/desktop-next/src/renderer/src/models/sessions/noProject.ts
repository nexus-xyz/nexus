import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { call } from '@/services/platform'
import { kept } from '../kept'
import { failed } from '../notices'
import { readProjects } from './lists'
import { ask } from '../change'

// A session with no project. On this computer it runs in the empty workspace (`~/nexus-electron/workspace`), which the engine knows as a
// folder like any other: this device remembers which one it is. In the cloud the server has its
// own kind for it, `kind: 'chat'`, which is a storage detail and never a word of the app.

export const useWorkspace = kept<string>('workspace')

/** Which project is only the folder for sessions with none. */
export const useWorkspaceProject = () => useWorkspace((s) => s.id)

/** The empty workspace's project on this computer, made when missing. */
export async function makeWorkspace(): Promise<string | undefined> {
  try {
    const folder = await call('app.emptyWorkspace')
    const { project } = await ask('local', 'addProject', { folder, picked: true })
    useWorkspace.put('id', project.id)
    await readProjects()
    return project.id
  } catch (error) {
    failed("Couldn't make the folder for sessions with no project")(error)
    return undefined
  }
}

/** The row as the lists file it: whatever stores a session with no project, it is a session with no project. */
export function filed(row: SessionRow, workspace: string | undefined): SessionRow {
  if (row.kind !== 'chat' && (!workspace || row.project !== workspace)) return row
  return { ...row, kind: 'code', project: null }
}
